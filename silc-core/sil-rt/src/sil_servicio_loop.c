/* sil_servicio_loop.c - Event loop del servicio con dispatch de handlers.
 *
 * Integra el servidor TCP con el scheduler de fibras (M:N o legacy):
 * - Acepta conexiones entrantes (async via sil_aio)
 * - Por cada conexión, crea una fibra que ejecuta el handler correspondiente
 * - Usa sil_aio para I/O async en las conexiones de cliente
 * - Dispatch de handlers por nombre de evento
 */

#include "sil_servicio.h"
#include "sil_fiber.h"
#include "sil_aio.h"
#include "sil_sched_mn.h"
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

/* ============================================================================
 * Tabla de handlers registrados (evento -> función handler)
 * ============================================================================ */

#define SIL_MAX_HANDLERS 64

typedef struct {
    const char *evento;
    void (*handler_fn)(SilHandlerContext *);
} SilHandlerEntry;

static SilHandlerEntry g_handler_table[SIL_MAX_HANDLERS];
static unsigned g_handler_count = 0;

/* Registra un handler para un evento.
 * Debe llamarse antes de sil_servicio_iniciar_loop. */
int sil_servicio_registrar_handler(const char *evento, void (*handler_fn)(SilHandlerContext *)) {
    if (!evento || !handler_fn) return -1;
    if (g_handler_count >= SIL_MAX_HANDLERS) return -1;

    for (unsigned i = 0; i < g_handler_count; i++) {
        if (strcmp(g_handler_table[i].evento, evento) == 0) {
            g_handler_table[i].handler_fn = handler_fn; /* sobrescribe */
            return 0;
        }
    }
    g_handler_table[g_handler_count].evento = evento;
    g_handler_table[g_handler_count].handler_fn = handler_fn;
    g_handler_count++;
    return 0;
}

/* Busca un handler por nombre de evento. */
static void (*sil_servicio_buscar_handler(const char *evento))(SilHandlerContext *) {
    for (unsigned i = 0; i < g_handler_count; i++) {
        if (strcmp(g_handler_table[i].evento, evento) == 0) {
            return g_handler_table[i].handler_fn;
        }
    }
    return NULL;
}

/* ============================================================================
 * Contexto de ejecución de un handler por conexión
 * ============================================================================ */

typedef struct {
    SilSocketFd fd;
    char ip[46];
    int puerto;
    SilArena *arena;
    SilAioCtx *aio_ctx;
    SilConexion *conn;
    const char *evento;       /* nombre del evento que disparó este handler */
    void *user_data;          /* puntero a scheduler (legacy o M:N) */
    bool usa_sched_mn;        /* true si usa Scheduler M:N, false si legacy */
} SilHandlerContext;

/* ============================================================================
 * Callback de aceptación (async via sil_aio)
 * ============================================================================ */

static void on_accept(void *arg, int resultado) {
    SilHandlerContext *ctx = (SilHandlerContext *)arg;

    if (resultado < 0) {
        free(ctx);
        return;
    }

    /* La conexión entrante dispara el evento "conexion_nueva" por defecto.
     * El handler registrado para ese evento recibirá este contexto. */
    void (*handler_fn)(SilHandlerContext *) = sil_servicio_buscar_handler("conexion_nueva");
    if (handler_fn) {
        /* Ejecutar handler en el scheduler apropiado */
        if (ctx->usa_sched_mn) {
            SilSchedMN *sched_mn = (SilSchedMN *)ctx->user_data;
            sil_sched_mn_encolar(sched_mn, (void (*)(void *))handler_fn, ctx);
        } else {
            SilScheduler *sched = (SilScheduler *)ctx->user_data;
            sil_sched_spawn(sched, (void (*)(void *))handler_fn, ctx);
        }
    } else {
        /* No hay handler registrado: cerrar conexión */
        sil_servicio_cerrar_conexion(ctx->conn);
        free(ctx);
    }
}

/* ============================================================================
 * Inicialización del loop de servicio
 * ============================================================================ */

int sil_servicio_iniciar_loop(SilServicio *servicio, void *scheduler, SilAioCtx *aio_ctx, SilArena *arena, bool usa_sched_mn) {
    if (!servicio || !servicio->activo || !scheduler || !aio_ctx || !arena) return -1;

    SilHandlerContext *ctx = (SilHandlerContext *)calloc(1, sizeof(SilHandlerContext));
    if (!ctx) return -1;

    ctx->fd = servicio->fd;
    ctx->arena = arena;
    ctx->aio_ctx = aio_ctx;
    ctx->user_data = scheduler;
    ctx->usa_sched_mn = usa_sched_mn;

    /* Registrar accept async en el aio_ctx */
    SilAioReq req = {0};
    req.op = 3; /* SIL_AIO_ACCEPT */
    req.fd = servicio->fd;
    req.buffer = NULL; /* fd del cliente se devuelve en callback */
    req.longitud = 0;
    req.offset = (uintptr_t)ctx;
    req.callback = on_accept;
    req.user_data = ctx;

    if (!sil_aio_leer(aio_ctx, &req)) {
        free(ctx);
        return -1;
    }

    return 0;
}

/* ============================================================================
 * API para handlers: envío/recv con validación de capacidades
 * ============================================================================ */

int sil_servicio_enviar(SilConexion *conn, SilArena *arena, SilCap_ *cap, const void *datos, size_t len) {
    if (!conn || conn->cliente_fd == SIL_SOCKET_INVALID || !arena || !cap) return -1;
    if (!sil_cap_validar_(cap, conn->ip, SIL_PERM_RED_)) return -1;

#ifdef _WIN32
    int enviado = send(conn->cliente_fd, (const char*)datos, (int)len, 0);
#else
    ssize_t enviado = send(conn->cliente_fd, datos, len, 0);
#endif
    return (enviado >= 0) ? 0 : -1;
}

int sil_servicio_recibir(SilConexion *conn, SilArena *arena, SilCap_ *cap, SilTexto_ *salida) {
    if (!conn || conn->cliente_fd == SIL_SOCKET_INVALID || !arena || !cap || !salida) return -1;
    if (!sil_cap_validar_(cap, conn->ip, SIL_PERM_RED_)) return -1;

    char buffer[4096];
#ifdef _WIN32
    int n = recv(conn->cliente_fd, buffer, sizeof(buffer), 0);
#else
    ssize_t n = recv(conn->cliente_fd, buffer, sizeof(buffer), 0);
#endif
    if (n <= 0) return -1;

    salida->ptr = (const char*)sil_arena_asignar_(arena, n + 1, 1);
    if (!salida->ptr) return -1;
    memcpy((void*)salida->ptr, buffer, n);
    salida->len = n;
    ((char*)salida->ptr)[n] = '\0';

    return 0;
}

void sil_servicio_cerrar_conexion(SilConexion *conn) {
    if (!conn || conn->cliente_fd == SIL_SOCKET_INVALID) return;
#ifdef _WIN32
    shutdown(conn->cliente_fd, SD_BOTH);
    closesocket(conn->cliente_fd);
#else
    shutdown(conn->cliente_fd, SHUT_RDWR);
    close(conn->cliente_fd);
#endif
    conn->cliente_fd = SIL_SOCKET_INVALID;
}

/* ============================================================================
 * Funciones helper para handlers generados por el backend C99
 * ============================================================================

/* Crea un contexto de handler para una conexión ya aceptada.
 * Usado por handlers de eventos personalizados (no "conexion_nueva"). */
SilHandlerContext *sil_servicio_crear_contexto_handler(SilConexion *conn, SilArena *arena, SilAioCtx *aio_ctx, void *scheduler, bool usa_sched_mn, const char *evento) {
    SilHandlerContext *ctx = (SilHandlerContext *)calloc(1, sizeof(SilHandlerContext));
    if (!ctx) return NULL;

    ctx->fd = conn->cliente_fd;
    strncpy(ctx->ip, conn->ip, sizeof(ctx->ip) - 1);
    ctx->puerto = conn->puerto;
    ctx->arena = arena;
    ctx->aio_ctx = aio_ctx;
    ctx->evento = evento;
    ctx->user_data = scheduler;
    ctx->usa_sched_mn = usa_sched_mn;

    return ctx;
}

/* Libera un contexto de handler */
void sil_servicio_destruir_contexto_handler(SilHandlerContext *ctx) {
    if (ctx) free(ctx);
}

/* Envía respuesta y cierra conexión (helper común para handlers request/response) */
int sil_servicio_responder_y_cerrar(SilHandlerContext *ctx, const void *datos, size_t len) {
    int r = sil_servicio_enviar(ctx->conn, ctx->arena, NULL, datos, len);
    sil_servicio_cerrar_conexion(ctx->conn);
    return r;
}

/* Lectura con timeout usando AIO (para handlers que necesitan leer request completo) */
int sil_servicio_leer_con_timeout(SilHandlerContext *ctx, SilTexto_ *salida, int timeout_ms) {
    if (!ctx || !ctx->aio_ctx) return -1;

    SilAioReq req = {0};
    req.op = 0; /* SIL_AIO_READ */
    req.fd = ctx->fd;
    req.buffer = NULL; /* se asigna en callback */
    req.longitud = 4096;
    req.timeout_ms = timeout_ms;

    /* Nota: implementación completa requeriría callback con SilTexto_* */
    /* Placeholder: lectura bloqueante simple por ahora */
    return sil_servicio_recibir(ctx->conn, ctx->arena, NULL, salida);
}
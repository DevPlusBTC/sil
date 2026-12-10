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
#include "sil_sched.h"
#include "sil_arena.h"
#include "sil_cap.h"
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <stdbool.h>
#include <errno.h>

#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
#else
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <unistd.h>
#include <sys/select.h>
#endif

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

/* Mutex para proteger la tabla en registros/consultas concurrentes */
#ifdef _WIN32
#include <windows.h>
static SRWLOCK g_handler_lock = SRWLOCK_INIT;
#define HANDLER_LOCK()    AcquireSRWLockExclusive(&g_handler_lock)
#define HANDLER_UNLOCK()  ReleaseSRWLockExclusive(&g_handler_lock)
#else
#include <pthread.h>
static pthread_mutex_t g_handler_lock = PTHREAD_MUTEX_INITIALIZER;
#define HANDLER_LOCK()    pthread_mutex_lock(&g_handler_lock)
#define HANDLER_UNLOCK()  pthread_mutex_unlock(&g_handler_lock)
#endif

/* Registra un handler para un evento.
 * Debe llamarse antes de sil_servicio_iniciar_loop. */
int sil_servicio_registrar_handler(const char *evento, void (*handler_fn)(SilHandlerContext *)) {
    if (!evento || !handler_fn) return -1;

    HANDLER_LOCK();
    if (g_handler_count >= SIL_MAX_HANDLERS) {
        HANDLER_UNLOCK();
        return -1;
    }
    for (unsigned i = 0; i < g_handler_count; i++) {
        if (strcmp(g_handler_table[i].evento, evento) == 0) {
            g_handler_table[i].handler_fn = handler_fn; /* sobrescribe */
            HANDLER_UNLOCK();
            return 0;
        }
    }
    g_handler_table[g_handler_count].evento = evento;
    g_handler_table[g_handler_count].handler_fn = handler_fn;
    g_handler_count++;
    HANDLER_UNLOCK();
    return 0;
}

/* Busca un handler por nombre de evento. */
static void (*sil_servicio_buscar_handler(const char *evento))(SilHandlerContext *) {
    HANDLER_LOCK();
    void (*found)(SilHandlerContext *) = NULL;
    for (unsigned i = 0; i < g_handler_count; i++) {
        if (strcmp(g_handler_table[i].evento, evento) == 0) {
            found = g_handler_table[i].handler_fn;
            break;
        }
    }
    HANDLER_UNLOCK();
    return found;
}

/* ============================================================================
 * Callback de aceptación (async via sil_aio)
 * Firma coincide con SilAioCallback: void (*)(SilAioReq*, void*, intptr_t)
 * ============================================================================ */

static void on_accept(SilAioReq *req, void *arg, intptr_t resultado) {
    (void)req;
    SilHandlerContext *ctx = (SilHandlerContext *)arg;

    if (resultado < 0) {
        free(ctx);
        return;
    }

    /* Extract the client fd and build a SilConexion for the handler. */
    SilSocketFd client_fd = (SilSocketFd)(intptr_t)resultado;
    SilConexion *conn = (SilConexion *)calloc(1, sizeof(SilConexion));
    if (!conn) {
        free(ctx);
        return;
    }
    conn->cliente_fd = client_fd;
    conn->puerto = 0;
    memset(conn->ip, 0, sizeof(conn->ip));

    /* Populate client IP via getpeername (best-effort, ignore failure) */
    struct sockaddr_storage ss;
    memset(&ss, 0, sizeof(ss));
#ifdef _WIN32
    int slen = sizeof(ss);
    if (getpeername(client_fd, (struct sockaddr*)&ss, &slen) == 0) {
#else
    socklen_t slen = sizeof(ss);
    if (getpeername((int)client_fd, (struct sockaddr*)&ss, &slen) == 0) {
#endif
        if (ss.ss_family == AF_INET) {
            struct sockaddr_in *sa4 = (struct sockaddr_in*)&ss;
            char ip_buf[INET_ADDRSTRLEN];
            if (inet_ntop(AF_INET, &sa4->sin_addr, ip_buf, sizeof(ip_buf))) {
                strncpy(conn->ip, ip_buf, sizeof(conn->ip) - 1);
                conn->puerto = (int)ntohs(sa4->sin_port);
            }
        } else if (ss.ss_family == AF_INET6) {
            struct sockaddr_in6 *sa6 = (struct sockaddr_in6*)&ss;
            char ip_buf[INET6_ADDRSTRLEN];
            if (inet_ntop(AF_INET6, &sa6->sin6_addr, ip_buf, sizeof(ip_buf))) {
                strncpy(conn->ip, ip_buf, sizeof(conn->ip) - 1);
                conn->puerto = (int)ntohs(sa6->sin6_port);
            }
        }
    }

    ctx->fd = client_fd;
    ctx->conn = conn;
    ctx->conn_own = true;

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
        /* No hay handler registrado: cerrar conexión y liberar */
        sil_servicio_cerrar_conexion(conn);
        free(conn);
        free(ctx);
    }
}

/* ============================================================================
 * Inicialización del loop de servicio
 *
 * Scheduler/aio_ctx/arena son void* (punteros opacos) para no acoplar
 * la cabecera a sil_sched.h / sil_aio.h / sil_arena.h:
 * el cuerpo los castea internamente.
 * ============================================================================ */

int sil_servicio_iniciar_loop(SilServicio *servicio, void *scheduler, void *aio_ctx_void, void *arena_void, bool usa_sched_mn) {
    SilAioCtx *aio_ctx = (SilAioCtx *)aio_ctx_void;
    SilArena  *arena   = (SilArena  *)arena_void;

    if (!servicio || !sil_servicio_activo(servicio) || !scheduler || !aio_ctx || !arena) return -1;

    SilSocketFd fd = sil_servicio_fd(servicio);

    SilHandlerContext *ctx = (SilHandlerContext *)calloc(1, sizeof(SilHandlerContext));
    if (!ctx) return -1;

    ctx->fd = fd;
    ctx->arena = (struct SilArena *)arena;
    ctx->aio_ctx = (struct SilAioCtx *)aio_ctx;
    ctx->user_data = scheduler;
    ctx->usa_sched_mn = usa_sched_mn;

    /* Registrar accept async en el aio_ctx */
    SilAioReq req;
    memset(&req, 0, sizeof(req));
    req.op = SIL_AIO_ACCEPT; /* aceptar conexiones entrantes */
    req.fd = (intptr_t)fd;
    req.buffer = NULL; /* fd del cliente se devuelve en callback */
    req.longitud = 0;
    req.offset = 0; /* no usado para ACCEPT; user_data ya pasa ctx */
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
 * Usa la API pública de sil_cap.h / sil_arena.h (tipos genéricos)
 * ============================================================================ */

/* Envía datos validando capacidad de red.
 * Retorna 0 en éxito, -1 en error (capacidad inválida, socket cerrado, error de envío). */
int sil_servicio_enviar(SilConexion *conn, SilArena *arena, const SilCapacidad *cap,
                        const void *datos, size_t len) {
    (void)arena; /* no usado en enviar, mantenido por compatibilidad de firma */
    if (!conn || conn->cliente_fd == SIL_SOCKET_INVALID) return -1;
    if (cap && sil_cap_validar(cap, conn->ip, SIL_CAP_RED, 0) != SIL_CAP_OK) return -1;

#ifdef _WIN32
    int enviado = send(conn->cliente_fd, (const char*)datos, (int)len, 0);
#else
    ssize_t enviado = send(conn->cliente_fd, datos, len, 0);
#endif
    return (enviado >= 0) ? 0 : -1;
}

/* Recibe datos validando capacidad de red.
 * Asigna buffer en la arena y devuelve puntero+longitud en salida.
 * Retorna 0 en éxito, -1 en error (capacidad inválida, socket cerrado, error de recv, sin memoria). */
int sil_servicio_recibir(SilConexion *conn, SilArena *arena, const SilCapacidad *cap,
                         void **salida_ptr, size_t *salida_len) {
    if (!conn || conn->cliente_fd == SIL_SOCKET_INVALID || !arena || !salida_ptr || !salida_len) return -1;
    if (cap && sil_cap_validar(cap, conn->ip, SIL_CAP_RED, 0) != SIL_CAP_OK) return -1;

    char buffer[4096];
#ifdef _WIN32
    int n = recv(conn->cliente_fd, buffer, sizeof(buffer), 0);
#else
    ssize_t n = recv(conn->cliente_fd, buffer, sizeof(buffer), 0);
#endif
    if (n <= 0) return -1;

    void *ptr = sil_arena_asignar(arena, (size_t)n + 1, 1);
    if (!ptr) return -1;
    memcpy(ptr, buffer, (size_t)n);
    ((char*)ptr)[n] = '\0';
    *salida_ptr = ptr;
    *salida_len = (size_t)n;
    return 0;
}

/* Crea un contexto de handler para una conexión ya aceptada. */
SilHandlerContext *sil_servicio_crear_contexto_handler(SilConexion *conn,
                                                       SilArena *arena,
                                                       SilAioCtx *aio_ctx,
                                                       void *scheduler,
                                                       bool usa_sched_mn,
                                                       const char *evento) {
    SilHandlerContext *ctx = (SilHandlerContext *)calloc(1, sizeof(SilHandlerContext));
    if (!ctx) return NULL;

    ctx->fd = conn->cliente_fd;
    size_t ip_len = sizeof(ctx->ip) - 1;
    strncpy(ctx->ip, conn->ip, ip_len);
    ctx->ip[ip_len] = '\0';
    ctx->puerto = conn->puerto;
    ctx->conn = conn;             /* el llamador garantiza que conn viva mientras ctx */
    ctx->conn_own = false;        /* el llamador es dueño de conn */
    ctx->arena = arena;
    ctx->aio_ctx = aio_ctx;
    ctx->evento = evento;
    ctx->user_data = scheduler;
    ctx->usa_sched_mn = usa_sched_mn;

    return ctx;
}

/* Libera un contexto de handler */
void sil_servicio_destruir_contexto_handler(SilHandlerContext *ctx) {
    if (!ctx) return;
    if (ctx->conn_own && ctx->conn) {
        free(ctx->conn);
    }
    free(ctx);
}

/* Envía respuesta y cierra conexión (helper común para handlers request/response) */
int sil_servicio_responder_y_cerrar(SilHandlerContext *ctx, const void *datos, size_t len) {
    if (!ctx || !ctx->conn) return -1;
    int r = sil_servicio_enviar(ctx->conn, ctx->arena, NULL, datos, len);
    sil_servicio_cerrar_conexion(ctx->conn);
    return r;
}

/* Lectura con timeout: espera en select() hasta que el socket sea legible.
 * timeout_ms <= 0: espera indefinida.
 * Retorna 0 en éxito, -1 en error/timeout. */
int sil_servicio_leer_con_timeout(SilHandlerContext *ctx, void **salida_ptr, size_t *salida_len, int timeout_ms) {
    if (!ctx || !ctx->conn) return -1;
    SilSocketFd fd = ctx->conn->cliente_fd;
    if (fd == SIL_SOCKET_INVALID) return -1;

    /* Esperar hasta que el socket sea legible */
    fd_set rfds;
    FD_ZERO(&rfds);
    FD_SET(fd, &rfds);
    struct timeval tv;
    tv.tv_sec = timeout_ms / 1000;
    tv.tv_usec = (timeout_ms % 1000) * 1000;

    int sel;
    do {
#ifdef _WIN32
        sel = select(0, &rfds, NULL, NULL, (timeout_ms > 0) ? &tv : NULL);
#else
        sel = select((int)fd + 1, &rfds, NULL, NULL, (timeout_ms > 0) ? &tv : NULL);
#endif
    } while (sel < 0 &&
#ifdef _WIN32
             WSAGetLastError() == WSAEINTR
#else
             errno == EINTR
#endif
    );
    if (sel <= 0) return -1;

    /* Socket legible: recv() no bloquea */
    return sil_servicio_recibir(ctx->conn, ctx->arena, NULL, salida_ptr, salida_len);
}

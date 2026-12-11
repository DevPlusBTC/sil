#ifndef SIL_SERVICIO_H
#define SIL_SERVICIO_H

#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

/* Forward declarations para evitar incluir headers completos en la cabecera pública. */
struct SilCapacidad;
typedef struct SilCapacidad SilCapacidad;
struct SilArena;
typedef struct SilArena SilArena;
struct SilAioCtx;

/* typedef guard: SilAioCtx se define completo en sil_aio.h; aquí solo forward + typedef opcional. */
#ifndef SIL_AIO_CTX_DEFINED
#define SIL_AIO_CTX_DEFINED
typedef struct SilAioCtx SilAioCtx;
#endif

/* Network service runtime for SIL.
 *
 * Proporciona funciones para crear servidores TCP:
 * - sil_servicio_crear: crea un socket servidor, bind+listen
 * - sil_servicio_aceptar: acepta conexiones entrantes (non-blocking, espera con select())
 * - sil_servicio_aceptar_async: versión async para integración con sil_aio
 * - sil_servicio_detener: cierra el socket servidor
 * - sil_servicio_fd: obtiene el fd del socket servidor
 */

#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
typedef SOCKET SilSocketFd;
#define SIL_SOCKET_INVALID INVALID_SOCKET
#else
#include <sys/socket.h>
#include <netinet/in.h>
#include <unistd.h>
typedef int SilSocketFd;
#define SIL_SOCKET_INVALID (-1)
#endif

typedef struct SilServicio SilServicio;

/* Configuración del servicio */
typedef struct {
    int puerto;              // Puerto TCP (ej. 8080)
    const char *protocolo;   // "tcp" (futuro: "udp", "tls")
    int backlog;             // Tamaño de cola de conexiones pendientes (default 128)
    bool reutilizar_direccion; // SO_REUSEADDR (default true)
} SilServicioConfig;

/* Resultado de aceptar una conexión */
typedef struct {
    SilSocketFd cliente_fd;
    char ip[46];             // IPv4 o IPv6 en formato string
    int puerto;              // Puerto del cliente
} SilConexion;

/* Contexto de ejecución de un handler por conexión.
 * Se pasa al callback del handler para acceder a la conexión, arena, AIO, etc. */
typedef struct {
    SilSocketFd fd;              // FD del cliente
    char ip[46];                 // IP del cliente
    int puerto;                  // Puerto del cliente
    struct SilArena *arena;      // Arena para asignaciones del handler
    struct SilAioCtx *aio_ctx;   // Contexto AIO para I/O async
    SilConexion *conn;           // Puntero a la conexión
    bool conn_own;               // true si el contexto allocateó conn (free en destruir)
    const char *evento;          // Nombre del evento que disparó el handler
    void *user_data;             // Puntero a scheduler (legacy o M:N)
    bool usa_sched_mn;           // true si usa Scheduler M:N, false si legacy
} SilHandlerContext;

/* Crea e inicializa un servicio TCP (socket + bind + listen).
 * Retorna puntero a SilServicio (opaco) o NULL en error.
 * El llamador debe llamar a sil_servicio_detener() para liberar. */
SilServicio* sil_servicio_crear(const SilServicioConfig *config);

/* Acepta una conexión entrante.
 * Socket non-blocking: espera con select() hasta que haya conexión pendiente.
 * Retorna 0 en éxito (llena *conexion), -1 en error.
 * En Windows, requiere que WSAStartup ya se haya llamado. */
int sil_servicio_aceptar(SilServicio *servicio, SilConexion *conexion);

/* Obtiene el file descriptor del socket servidor (para uso con sil_aio/epoll).
 * Retorna SIL_SOCKET_INVALID si no está disponible. */
SilSocketFd sil_servicio_fd(const SilServicio *servicio);

/* Detiene y destruye el servicio (cierra socket, libera recursos). */
void sil_servicio_detener(SilServicio *servicio);

/* Verifica si el servicio está activo (socket abierto y escuchando). */
bool sil_servicio_activo(const SilServicio *servicio);

/* Cierra una conexión de cliente (libera el fd).
 * No libera el struct SilConexion: eso es responsabilidad del llamador. */
void sil_servicio_cerrar_conexion(SilConexion *conn);

/* Registra un handler para un evento de red. */
int sil_servicio_registrar_handler(const char *evento, void (*handler_fn)(SilHandlerContext *));

/* Inicia el event loop de servicio (async accept + dispatch).
 * scheduler/aio_ctx/arena son punteros opacos (void*) para no acoplar
 * esta cabecera a sil_sched.h / sil_aio.h / sil_arena.h: el cuerpo del
 * loop los castea internamente. */
int sil_servicio_iniciar_loop(SilServicio *servicio, void *scheduler, void *aio_ctx, void *arena, bool usa_sched_mn);

/* ============================================================================
 * Utilidades para handlers de conexión (API pública genérica)
 * ============================================================================ */

/* Envía datos validando capacidad de red.
 * Retorna 0 en éxito, -1 en error (capacidad inválida, socket cerrado, error de envío). */
int sil_servicio_enviar(SilConexion *conn, SilArena *arena, const SilCapacidad *cap,
                        const void *datos, size_t len);

/* Recibe datos validando capacidad de red.
 * Asigna buffer en la arena y devuelve puntero+longitud en salida.
 * Retorna 0 en éxito, -1 en error (capacidad inválida, socket cerrado, error de recv, sin memoria). */
int sil_servicio_recibir(SilConexion *conn, SilArena *arena, const SilCapacidad *cap,
                         void **salida_ptr, size_t *salida_len);

/* Crea un contexto de handler para una conexión ya aceptada. */
SilHandlerContext *sil_servicio_crear_contexto_handler(SilConexion *conn,
                                                       SilArena *arena,
                                                       SilAioCtx *aio_ctx,
                                                       void *scheduler,
                                                       bool usa_sched_mn,
                                                       const char *evento);

/* Libera un contexto de handler. */
void sil_servicio_destruir_contexto_handler(SilHandlerContext *ctx);

/* Envía respuesta y cierra conexión (helper común para handlers request/response). */
int sil_servicio_responder_y_cerrar(SilHandlerContext *ctx, const void *datos, size_t len);

/* Lectura con timeout: espera en select() hasta que el socket sea legible.
 * timeout_ms <= 0: espera indefinida. Retorna 0 en éxito, -1 en error/timeout. */
int sil_servicio_leer_con_timeout(SilHandlerContext *ctx, void **salida_ptr, size_t *salida_len, int timeout_ms);

#endif // SIL_SERVICIO_H
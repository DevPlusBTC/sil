#ifndef SIL_SCHED_H
#define SIL_SCHED_H

#include <stdint.h>
#include <stddef.h>

/* Scheduler M:N - modelo de hilos de trabajo con work-stealing.
 *
 * Cada hilo OS (worker) tiene su propio deque local (Chase-Lev).
 * Las tareas nuevas pueden encolarse en el deque local del caller
 * o en una cola global MPSC si el caller no tiene worker asociado.
 *
 * Los workers roban trabajo de los deques de otros cuando se quedan sin trabajo.
 *
 * Nota: La implementación completa (work-stealing, pthreads) solo está
 * disponible en Linux/POSIX. En Windows, las funciones retornan
 * SIL_SCHED_NO_SOPORTADO / NULL como stubs.
 */

#ifdef __cplusplus
extern "C" {
#endif

/* Opaco: handle de un scheduler M:N. */
typedef struct SilSchedMN SilSchedMN;

/* Callback de trabajo: la función que ejecuta una fibra/tarea. */
typedef void (*SilTrabajoFn)(void *arg);

/* Configuración del pool de workers. */
typedef struct {
    unsigned n_workers;          /* número de hilos OS (0 = nproc) */
    unsigned deque_capacidad;    /* capacidad del deque local (potencia de 2, 0 = 1024) */
    unsigned flags;              /* SIL_SCHED_FLAG_* */
} SilSchedMNConfig;

/* Flags de configuración. */
#define SIL_SCHED_FLAG_AFINIDAD   (1u << 0)  /* fijar workers a CPUs (Linux) */
#define SIL_SCHED_FLAG_STEAL      (1u << 1)  /* habilitar work-stealing */

/* Códigos de error. */
#define SIL_SCHED_OK              0
#define SIL_SCHED_ERROR           -1
#define SIL_SCHED_NO_MEM          -2
#define SIL_SCHED_NO_SOPORTADO    -3  /* Windows / sin pthreads */

/* Crea un scheduler M:N. Retorna NULL en error (OOM, pthread_create falla). */
SilSchedMN *sil_sched_mn_crear(const SilSchedMNConfig *cfg);

/* Destruye el scheduler: detiene workers, drena colas, libera memoria. */
void sil_sched_mn_destruir(SilSchedMN *s);

/* Encola trabajo en el scheduler.
 *
 * Si el hilo llamador es un worker del pool, encola en su deque local.
 * Si no, encola en la cola global MPSC (los workers la drenan periódicamente).
 * Retorna 1 si se encoló, 0 si cola llena / scheduler destruido / no soportado. */
int sil_sched_mn_encolar(SilSchedMN *s, void (*fn)(void *), void *arg);

/* Espera a que se completen todas las tareas encoladas (bloquea al caller).
 * No detiene los workers; solo drena las colas actuales. */
void sil_sched_mn_esperar(SilSchedMN *s);

/* Detiene el scheduler: no acepta más trabajo, workers terminan tras drenar. */
void sil_sched_mn_detener(SilSchedMN *s);

/* API legacy: el scheduler single-thread (round-robin) se mantiene como
 * `SilScheduler` en sil_fiber.h. El nuevo M:N no rompe ese ABI. */

#ifdef __cplusplus
}
#endif

#endif /* SIL_SCHED_H */
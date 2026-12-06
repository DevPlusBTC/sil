/* sil_sched_mn.c - Scheduler M:N con work-stealing (Chase-Lev deque + MPSC).
 *
 * Windows: stubs que retornan false/NULL (sin pthreads nativo).
 * POSIX:   implementación completa con pthreads + work-stealing.
 */

#include "sil_sched.h"
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <stdbool.h>

#if defined(_WIN32)
/* Windows: sin soporte pthreads nativo. */
#define SIL_SCHED_NO_SOPORTADO -3

SilSchedMN *sil_sched_mn_crear(const SilSchedMNConfig *cfg) {
    (void)cfg;
    return NULL;
}

void sil_sched_mn_destruir(SilSchedMN *s) {
    (void)s;
}

bool sil_sched_mn_encolar(SilSchedMN *s, SilTrabajoFn fn, void *arg) {
    (void)s; (void)fn; (void)arg;
    return false;
}

void sil_sched_mn_esperar(SilSchedMN *s) {
    (void)s;
}

void sil_sched_mn_detener(SilSchedMN *s) {
    (void)s;
}

#else
/* POSIX: implementación completa con pthreads + work-stealing. */
#include <pthread.h>
#include <sched.h>
#include <unistd.h>
#include <stdatomic.h>
#include <stddef.h>

/* ============================================================================
 * MPSC Queue (cola global de tareas) - Michael & Scott lock-free
 * ============================================================================ */

typedef struct MpscNodo {
    SilTrabajoFn fn;
    void *arg;
    _Atomic(struct MpscNodo *) next;
} MpscNodo;

typedef struct {
    _Atomic(MpscNodo *) head;
    _Atomic(MpscNodo *) tail;
} MpscQueue;

static void mpsc_init(MpscQueue *q) {
    MpscNodo *dummy = (MpscNodo *)calloc(1, sizeof(MpscNodo));
    atomic_init(&q->head, dummy);
    atomic_init(&q->tail, dummy);
}

static void mpsc_destroy(MpscQueue *q) {
    MpscNodo *n = atomic_load_explicit(&q->head, memory_order_acquire);
    while (n) {
        MpscNodo *next = atomic_load_explicit(&n->next, memory_order_acquire);
        free(n);
        n = next;
    }
}

static bool mpsc_push(MpscQueue *q, SilTrabajoFn fn, void *arg) {
    MpscNodo *n = (MpscNodo *)malloc(sizeof(MpscNodo));
    if (!n) return false;
    n->fn = fn;
    n->arg = arg;
    atomic_init(&n->next, NULL);

    MpscNodo *prev = atomic_exchange_explicit(&q->tail, n, memory_order_acq_rel);
    atomic_store_explicit(&prev->next, n, memory_order_release);
    return true;
}

/* Drena la cola y ejecuta cada tarea. Retorna true si hubo trabajo. */
static bool mpsc_drain(MpscQueue *q) {
    MpscNodo *head = atomic_load_explicit(&q->head, memory_order_acquire);
    MpscNodo *next = atomic_load_explicit(&head->next, memory_order_acquire);
    if (!next) return false;

    /* Avanza head al primer nodo real */
    atomic_store_explicit(&q->head, next, memory_order_release);

    /* Ejecuta todos los nodos disponibles */
    MpscNodo *cur = next;
    while (cur) {
        SilTrabajoFn fn = cur->fn;
        void *arg = cur->arg;
        MpscNodo *tmp = cur;
        cur = atomic_load_explicit(&cur->next, memory_order_acquire);
        fn(arg);
        free(tmp);
    }
    return true;
}

/* ============================================================================
 * Chase-Lev Work-Stealing Deque (cola local por worker)
 * ============================================================================ */

#define DEQUE_MIN_CAP 64

typedef struct {
    _Atomic(size_t) top;      /* índice de pop (push = top - 1) */
    _Atomic(size_t) bottom;   /* índice de push */
    _Atomic(void **) array;   /* buffer circular (capacidad potencia de 2) */
    size_t mask;              /* array_size - 1 */
} Deque;

static bool deque_init(Deque *d, size_t capacidad) {
    /* Redondear a potencia de 2 */
    size_t cap = capacidad;
    if (cap < DEQUE_MIN_CAP) cap = DEQUE_MIN_CAP;
    cap--;
    cap |= cap >> 1;
    cap |= cap >> 2;
    cap |= cap >> 4;
    cap |= cap >> 8;
    cap |= cap >> 16;
#if SIZE_MAX > 0xFFFFFFFF
    cap |= cap >> 32;
#endif
    cap++;

    void **arr = (void **)calloc(cap, sizeof(void *));
    if (!arr) return false;

    atomic_init(&d->top, 0);
    atomic_init(&d->bottom, 0);
    atomic_init(&d->array, arr);
    d->mask = cap - 1;
    return true;
}

static void deque_destroy(Deque *d) {
    void **arr = atomic_load_explicit(&d->array, memory_order_acquire);
    free(arr);
}

static bool deque_push_bottom(Deque *d, void *trabajo) {
    size_t b = atomic_load_explicit(&d->bottom, memory_order_relaxed);
    size_t t = atomic_load_explicit(&d->top, memory_order_acquire);
    if (b - t > d->mask) return false; /* lleno */

    void **arr = atomic_load_explicit(&d->array, memory_order_acquire);
    arr[b & d->mask] = trabajo;
    atomic_thread_fence(memory_order_release);
    atomic_store_explicit(&d->bottom, b + 1, memory_order_release);
    return true;
}

/* Pop desde bottom (owner) - retorna NULL si vacío */
static void *deque_pop_bottom(Deque *d) {
    size_t b = atomic_load_explicit(&d->bottom, memory_order_relaxed);
    if (b == 0) return NULL;

    size_t b2 = b - 1;
    atomic_store_explicit(&d->bottom, b2, memory_order_relaxed);
    atomic_thread_fence(memory_order_seq_cst);

    size_t t = atomic_load_explicit(&d->top, memory_order_acquire);
    if (t > b2) {
        /* underflow: restaurar bottom y reportar vacío */
        atomic_store_explicit(&d->bottom, b, memory_order_relaxed);
        return NULL;
    }

    void **arr = atomic_load_explicit(&d->array, memory_order_acquire);
    void *trabajo = arr[b2 & d->mask];

    if (t == b2) {
        /* Último elemento: carrera con steal */
        if (!atomic_compare_exchange_strong_explicit(
                &d->top, &t, t + 1, memory_order_seq_cst, memory_order_relaxed)) {
            /* steal ganó: no hay trabajo para owner */
            atomic_store_explicit(&d->bottom, b, memory_order_relaxed);
            return NULL;
        }
        /* Owner ganó: resetear índices */
        atomic_store_explicit(&d->top, t + 1, memory_order_relaxed);
        atomic_store_explicit(&d->bottom, t + 1, memory_order_relaxed);
    }
    return trabajo;
}

/* Pop desde top (thief) - retorna NULL si vacío o conflicto */
static void *deque_steal(Deque *d) {
    size_t t = atomic_load_explicit(&d->top, memory_order_acquire);
    atomic_thread_fence(memory_order_seq_cst);
    size_t b = atomic_load_explicit(&d->bottom, memory_order_acquire);

    if (t >= b) return NULL; /* vacío */

    void **arr = atomic_load_explicit(&d->array, memory_order_acquire);
    void *trabajo = arr[t & d->mask];

    if (!atomic_compare_exchange_strong_explicit(
            &d->top, &t, t + 1, memory_order_seq_cst, memory_order_relaxed)) {
        return NULL; /* conflicto: otro thief o owner */
    }
    return trabajo;
}

/* ============================================================================
 * Worker thread pool
 * ============================================================================ */

typedef struct Worker {
    SilSchedMN *sched;
    unsigned id;
    Deque deque;
    pthread_t hilo;
    _Atomic(bool) activo;
} Worker;

struct SilSchedMN {
    Worker *workers;
    unsigned n_workers;
    MpscQueue cola_global;
    _Atomic(bool) detenido;
    _Atomic(bool) corriendo;
};

static void *worker_fn(void *arg) {
    Worker *w = (Worker *)arg;
    SilSchedMN *s = w->sched;

    while (atomic_load_explicit(&w->activo, memory_order_acquire)) {
        void *trabajo = NULL;

        /* 1. Intentar pop local */
        trabajo = deque_pop_bottom(&w->deque);

        /* 2. Si vacío, intentar steal de otro worker aleatorio */
        if (!trabajo) {
            for (unsigned intento = 0; intento < s->n_workers * 2; intento++) {
                unsigned victim = (w->id + 1 + intento) % s->n_workers;
                if (victim == w->id) continue;
                trabajo = deque_steal(&s->workers[victim].deque);
                if (trabajo) break;
            }
        }

        /* 3. Si aún vacío, drenar cola global */
        if (!trabajo) {
            if (mpsc_drain(&s->cola_global)) continue; /* hubo trabajo global */
        }

        /* 4. Si todo vacío, ceder CPU */
        if (!trabajo) {
            sched_yield();
        } else {
            /* Ejecutar trabajo: es un puntero a struct { fn, arg } */
            typedef struct { SilTrabajoFn fn; void *arg; } TrabajoItem;
            TrabajoItem *item = (TrabajoItem *)trabajo;
            item->fn(item->arg);
            free(item);
        }
    }
    return NULL;
}

/* Empaqueta fn+arg en un item para el deque/cola */
static void *empaquetar_trabajo(SilTrabajoFn fn, void *arg) {
    typedef struct { SilTrabajoFn fn; void *arg; } TrabajoItem;
    TrabajoItem *item = (TrabajoItem *)malloc(sizeof(TrabajoItem));
    if (!item) return NULL;
    item->fn = fn;
    item->arg = arg;
    return item;
}

SilSchedMN *sil_sched_mn_crear(const SilSchedMNConfig *cfg) {
    if (!cfg) return NULL;

    SilSchedMN *s = (SilSchedMN *)calloc(1, sizeof(SilSchedMN));
    if (!s) return NULL;

    s->n_workers = cfg->n_workers;
    if (s->n_workers == 0) {
        s->n_workers = (unsigned)sysconf(_SC_NPROCESSORS_ONLN);
        if (s->n_workers == 0) s->n_workers = 1;
    }
    if (s->n_workers > 256) s->n_workers = 256;

    s->workers = (Worker *)calloc(s->n_workers, sizeof(Worker));
    if (!s->workers) { free(s); return NULL; }

    size_t deque_cap = cfg->deque_capacidad ? cfg->deque_capacidad : 1024;
    for (unsigned i = 0; i < s->n_workers; i++) {
        Worker *w = &s->workers[i];
        w->sched = s;
        w->id = i;
        if (!deque_init(&w->deque, deque_cap)) {
            for (unsigned j = 0; j < i; j++) deque_destroy(&s->workers[j].deque);
            free(s->workers); free(s); return NULL;
        }
    }

    mpsc_init(&s->cola_global);
    atomic_init(&s->detenido, false);
    atomic_init(&s->corriendo, false);

    /* Lanzar workers */
    for (unsigned i = 0; i < s->n_workers; i++) {
        Worker *w = &s->workers[i];
        atomic_init(&w->activo, true);
        int rc = pthread_create(&w->hilo, NULL, worker_fn, w);
        if (rc != 0) {
            atomic_store_explicit(&w->activo, false, memory_order_release);
            for (unsigned j = 0; j < i; j++) {
                atomic_store_explicit(&s->workers[j].activo, false, memory_order_release);
                pthread_join(s->workers[j].hilo, NULL);
                deque_destroy(&s->workers[j].deque);
            }
            mpsc_destroy(&s->cola_global);
            free(s->workers); free(s); return NULL;
        }
        if (cfg->flags & SIL_SCHED_FLAG_AFINIDAD) {
            cpu_set_t cpuset; CPU_ZERO(&cpuset); CPU_SET(i, &cpuset);
            pthread_setaffinity_np(w->hilo, sizeof(cpu_set_t), &cpuset);
        }
    }

    atomic_store_explicit(&s->corriendo, true, memory_order_release);
    return s;
}

void sil_sched_mn_destruir(SilSchedMN *s) {
    if (!s) return;
    sil_sched_mn_detener(s);

    for (unsigned i = 0; i < s->n_workers; i++) {
        Worker *w = &s->workers[i];
        pthread_join(w->hilo, NULL);
        deque_destroy(&w->deque);
    }
    mpsc_destroy(&s->cola_global);
    free(s->workers);
    free(s);
}

bool sil_sched_mn_encolar(SilSchedMN *s, SilTrabajoFn fn, void *arg) {
    if (!s || atomic_load_explicit(&s->detenido, memory_order_acquire)) return false;
    void *item = empaquetar_trabajo(fn, arg);
    if (!item) return false;

    /* Buscar worker local via TLS (simplificado: round-robin estático) */
    static _Atomic(unsigned) next_worker = 0;
    unsigned w = atomic_fetch_add_explicit(&next_worker, 1, memory_order_relaxed) % s->n_workers;

    if (deque_push_bottom(&s->workers[w].deque, item)) return true;

    /* Deque local lleno: cola global */
    if (mpsc_push(&s->cola_global, fn, arg)) {
        free(item);
        return true;
    }
    free(item);
    return false;
}

void sil_sched_mn_esperar(SilSchedMN *s) {
    if (!s) return;
    /* Spin drenando colas hasta que todo esté vacío */
    while (true) {
        bool trabajo = false;
        for (unsigned i = 0; i < s->n_workers; i++) {
            if (deque_pop_bottom(&s->workers[i].deque)) trabajo = true;
        }
        if (mpsc_drain(&s->cola_global)) trabajo = true;
        if (!trabajo) break;
        sched_yield();
    }
}

void sil_sched_mn_detener(SilSchedMN *s) {
    if (!s) return;
    atomic_store_explicit(&s->detenido, true, memory_order_release);
    /* Esperar a que workers terminen (ya no aceptan trabajo) */
    while (atomic_load_explicit(&s->corriendo, memory_order_acquire)) {
        usleep(1000);
    }
}

#endif
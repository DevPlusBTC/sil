/*
 * Contrato de codigo generado por silc-backend C99 (R-03b-1a3).
 *
 * SIL no tiene `print`; `silc run` usa `emitir` de UNA tarea (sin scheduler,
 * `tareas.len()==1`, `gcc`, sin spawn), no soporta `(spawn ...)`. Asi que el
 * orden de dos tareas + `(yield)` no se ve desde SIL. Este test reproduce las
 * formas que emite `silc build --target c99` (`emitir_programa`, scheduler
 * real; no VERBATIM, p.ej. `sil_arena_main_` se reduce a int) para:
 *
 *   (task a (params) (returns i64) (body (yield) (return 0)))
 *   (task b (params) (returns i64) (body (yield) (return 0)))
 *   (task principal (params) (returns i64) (body (spawn a) (spawn b) (return 0)))
 *
 *   sil_fibra_yield();                                  // Operacion::Yield
 *   sil_sched_spawn(sil_sched_main_, sil_fibra_a, 0);   // Operacion::CrearFibra
 *   sil_sched_spawn(sil_sched_main_, sil_fibra_b, 0);
 *   sil_sched_main_ = sil_sched_crear(1);               // antes de encolar
 *   principal(...);                                     // sincrona, ANTES del sched
 *   sil_sched_ejecutar(sil_sched_main_);
 *   sil_sched_destruir(sil_sched_main_);
 *
 * `sil_arena_main_` se reduce a un int: el scheduler no lo usa y la tarea lo
 * ignora. Enlaza el `fiber.c` real. Round-robin + yield reanuda -> "ABab".
 */
#include "sil_fiber.h"
#include "sil_test.h"

SilScheduler *sil_sched_main_; /* emitido por silc-backend */
static int sil_arena_main_;    /* dummy; `SilArena_` no afecta al orden */

static char traza[8];
static unsigned traza_n;

static void trazar(char c) {
    traza[traza_n++] = c;
    traza[traza_n] = '\0';
}

/* `(task a ... (yield) ...)` + instrumentacion de orden (no emitible desde SIL) */
static void a(void *arena) {
    (void)arena;
    trazar('A');
    sil_fibra_yield();
    trazar('a');
}

/* wrapper emitido por silc para `sil_sched_spawn(..., sil_fibra_a, 0)` */
static void sil_fibra_a(void *ctx) { (void)ctx; a(&sil_arena_main_); }

static void b(void *arena) {
    (void)arena;
    trazar('B');
    sil_fibra_yield();
    trazar('b');
}

static void sil_fibra_b(void *ctx) { (void)ctx; b(&sil_arena_main_); }

/* `(task principal ... (spawn a) (spawn b) ...)`; main la llama sincrona */
static void principal(void *arena) {
    (void)arena;
    sil_sched_spawn(sil_sched_main_, sil_fibra_a, 0);
    sil_sched_spawn(sil_sched_main_, sil_fibra_b, 0);
}

int main(void) {
    traza_n = 0;
    traza[0] = '\0';

    sil_sched_main_ = sil_sched_crear(1); /* emitido */
    ST_CHECK(sil_sched_main_ != NULL);

    principal(&sil_arena_main_);          /* sincrona, antes del scheduler */
    sil_sched_ejecutar(sil_sched_main_);

    ST_CHECK_STR(traza, "ABab");          /* round-robin + yield reanuda */
    sil_sched_destruir(sil_sched_main_);
    ST_FIN();
}

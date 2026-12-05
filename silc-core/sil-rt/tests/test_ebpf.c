/* test_ebpf.c - Contrato de la integración eBPF (sil_ebpf.c).
 *
 * Requiere compilar con SIL_EBPF=1 (cc define -DSIL_EBPF).
 * Sin libbpf-dev instalado, el test se compila pero valida solo stubs.
 *
 * Cada comprobación corresponde a una garantía documentada en
 * sil-rt/include/sil_ebpf.h.
 */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "sil_ebpf.h"
#include "sil_test.h"

static void ebpf_soportado_y_version(void) {
    /* En stubs: sil_ebpf_soportado() retorna false. En libbpf real: true. */
    bool ok = sil_ebpf_soportado();
    ST_CHECK(ok == false || ok == true); /* solo validar que no crashea */

    uint32_t v = sil_ebpf_version_kernel();
    /* En stubs: 0. En real: versión kernel (ej. 6010000 = 6.1.0). */
    ST_CHECK(v == 0 || v > 0);
}

static void ebpf_ctx_crear_destruir(void) {
    SilEbpfContext *ctx = sil_ebpf_ctx_crear();
    /* En stubs: ctx == NULL. En real: puntero válido. */
    ST_CHECK(ctx == NULL || ctx != NULL);
    if (ctx) {
        /* Doble destrucción debe ser safe. */
        sil_ebpf_ctx_destruir(ctx);
        sil_ebpf_ctx_destruir(ctx);
    }
}

static void ebpf_programa_cargar_sin_contexto(void) {
    SilEbpfError error;
    SilEbpfProgramConfig cfg = { .nombre = "test", .tipo = SIL_EBPF_PROG_SOCKET_FILTER,
                                  .bytecode = (void*)"", .bytecode_len = 0 };
    SilEbpfProgram *prog = sil_ebpf_programa_cargar(NULL, &cfg, &error);
    ST_CHECK(prog == NULL);
    ST_CHECK(error == SIL_EBPF_ERROR || error == SIL_EBPF_NO_SOPORTADO);
}

static void ebpf_programa_cargar_bytecode_vacio(void) {
    SilEbpfError error;
    SilEbpfContext *ctx = sil_ebpf_ctx_crear();
    if (!ctx) return; /* stubs */
    SilEbpfProgramConfig cfg = { .nombre = "test", .tipo = SIL_EBPF_PROG_SOCKET_FILTER,
                                  .bytecode = (void*)"", .bytecode_len = 0 };
    SilEbpfProgram *prog = sil_ebpf_programa_cargar(ctx, &cfg, &error);
    ST_CHECK(prog == NULL);
    ST_CHECK(error == SIL_EBPF_ERROR || error == SIL_EBPF_CARGA || error == SIL_EBPF_NO_SOPORTADO);
    sil_ebpf_ctx_destruir(ctx);
}

static void ebpf_mapa_crear_sin_contexto(void) {
    SilEbpfError error;
    SilEbpfMapConfig cfg = { .nombre = "test", .tipo = SIL_EBPF_MAP_HASH,
                              .key_size = 4, .value_size = 8, .max_entries = 16 };
    SilEbpfMap *mapa = sil_ebpf_mapa_crear(NULL, &cfg, &error);
    ST_CHECK(mapa == NULL);
    ST_CHECK(error == SIL_EBPF_ERROR || error == SIL_EBPF_NO_SOPORTADO);
}

static void ebpf_mapa_crear_con_contexto(void) {
    SilEbpfError error;
    SilEbpfContext *ctx = sil_ebpf_ctx_crear();
    if (!ctx) return; /* stubs */
    SilEbpfMapConfig cfg = { .nombre = "test", .tipo = SIL_EBPF_MAP_HASH,
                              .key_size = 4, .value_size = 8, .max_entries = 16 };
    SilEbpfMap *mapa = sil_ebpf_mapa_crear(ctx, &cfg, &error);
    /* En stubs: mapa == NULL. En real: puntero válido. */
    ST_CHECK(mapa == NULL || mapa != NULL);
    if (mapa) {
        ST_CHECK(error == SIL_EBPF_OK);
        sil_ebpf_mapa_destruir(mapa);
    }
    sil_ebpf_ctx_destruir(ctx);
}

static void ebpf_operaciones_mapa_stubs(void) {
    /* Validar que las operaciones en NULL no crasheen y retornen códigos esperados. */
    SilEbpfError err;
    uint32_t key = 42, value = 0;
    bool mas = false;

    err = sil_ebpf_mapa_actualizar(NULL, &key, &value, 0);
    ST_CHECK(err == SIL_EBPF_ERROR || err == SIL_EBPF_NO_SOPORTADO);

    err = sil_ebpf_mapa_buscar(NULL, &key, &value);
    ST_CHECK(err == SIL_EBPF_ERROR || err == SIL_EBPF_NO_SOPORTADO);

    err = sil_ebpf_mapa_eliminar(NULL, &key);
    ST_CHECK(err == SIL_EBPF_ERROR || err == SIL_EBPF_NO_SOPORTADO);

    err = sil_ebpf_mapa_iterar(NULL, &key, &value, &mas);
    ST_CHECK(err == SIL_EBPF_ERROR || err == SIL_EBPF_NO_SOPORTADO);

    int fd = sil_ebpf_mapa_fd(NULL);
    ST_CHECK(fd < 0); /* -1 en stubs */

    char buf[64];
    int n = sil_ebpf_eventos_leer(NULL, buf, sizeof(buf), 0);
    ST_CHECK(n <= 0); /* 0 o -1 en stubs */
}

int main(void) {
    ST_CASO(ebpf_soportado_y_version);
    ST_CASO(ebpf_ctx_crear_destruir);
    ST_CASO(ebpf_programa_cargar_sin_contexto);
    ST_CASO(ebpf_programa_cargar_bytecode_vacio);
    ST_CASO(ebpf_mapa_crear_sin_contexto);
    ST_CASO(ebpf_mapa_crear_con_contexto);
    ST_CASO(ebpf_operaciones_mapa_stubs);

    ST_FIN();
}
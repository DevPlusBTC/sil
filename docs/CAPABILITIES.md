# Capacidades verificadas

Regla (`CONTRIBUTING.md`): una capacidad se documenta como ✅ solo si (a) compila en CI, (b) tiene un test que la ejecuta y (c) el test falla si se rompe. Esta tabla es el mapa vigente; `docs/WHITE_PAPER.md` es la matriz de estado y `docs/AUDITORIA.md` es histórica.

| Capacidad | Evidencia (test) | Comando |
|---|---|---|
| Reader y parser S-exp | `reader::tests::*`, `pipeline_publico_sexp_ast`, proptests de roundtrip | `cargo test -p silc-frontend --locked` |
| AST y aridad de declaraciones | `declaraciones_sin_nombre_devuelven_error`, `formas_mal_uso_fallan_en_parse` | `cargo test -p silc-frontend --locked` |
| Lowering SSA e invariantes | `lower::tests::*`, `let_genera_definicion_ssa_usada_por_la_demostracion` | `cargo test -p silc-causal-ir --locked` |
| Formas nuevas (while/if/capas) | `mientras_es_un_bucle_real`, `si_sino_baja_a_rama`, `formas_nuevas_bajan` | `cargo test -p silc-causal-ir --locked` |
| Verificación por intervalos | `smt::tests::*` (meta válida/falsa, caché, contraejemplo) | `cargo test -p silc-causal-ir --locked` |
| Fallback Z3 | tests del backend Z3 con feature | `cargo test --workspace --locked --features smt` |
| Backend C99 | `c99::tests::*`, incl. `gcc_acepta_*` | `cargo test -p silc-backend --locked` |
| Backend WASM (incl. `mientras`) | `wasm::tests::mientras_bloque_valido`, `si_bloque_valido` | `cargo test -p silc-backend --locked` |
| Backend LLVM | `emit_llvm_simple_task` (Linux, LLVM 17) | job `llvm-test` de `ci-heavy.yml` |
| Runtime C: arenas/canales/fibras | 52 casos C (ASan/UBSan/TSan) | `scripts/run_c_tests.sh` |
| `CerrarCanal` (R-02) | `cerrar_canal_emite_destruir`, `mil_canales_se_cierran` (1.000 canales), runtime C recycling test, `cerrar_canal_orden` (R-03b-1a4: orden + no-unblock ejecutable) | `cargo test -p silc-backend --locked`; `scripts/run_c_tests.sh` |
| `(yield)` (R-03b) | forma 25; `Operacion::Yield`; C99 `sil_fibra_yield`; scheduler `sil-rt/fiber.c` `sil_sched_*`; round-robin; no termina; no standalone; WASM rechaza; LLVM rechaza `(yield)` | `test_sched_gen`, `test_fiber`, `yield_emite_sil_fibra_yield`, `yield_rechazado_llvm`, `silc build --target c99`; `scripts/run_c_tests.sh` |
| Capacidades HMAC | `tests_capacidad::*` | `cargo test -p silc-runtime --locked` |
| Contratos Rust (require/ensure/invariant) | `tests::test_require_*`, `test_invariant_*` | `cargo test -p silc-runtime --locked` |
| NVM y CRC64/HMAC | `tests_nvm::*` | `cargo test -p silc-runtime --locked` |
| eBPF (stubs, opt-in) | `tests_ebpf_stubs::*`; hardware no verificado | `cargo test -p silc-runtime --locked` |
| TPM 2.0 (solo Windows) | `m34_tpm2` tests | `cargo test -p silc-runtime --locked` en Windows |
| CLI check/build/emit | `tests::check_ok`, `build_c99_genera_archivo`, `emit_smt_muestra_script`, `check_json_ok`, `check_json_failure` | `cargo test -p silc-cli --locked` |
| Servidor LSP | `lsp::tests::*` (18 tests) | `cargo test -p silc-cli --locked` |
| Build reproducible | doble build + sha256 idéntico | job `reproducible build (2x sha256)` |
| Fuzz de roundtrip | targets `cargo fuzz` con ASan | job `fuzz` de `ci-heavy.yml` |
| Ejemplos de la documentación | `silc check` sobre bloques `lisp` no marcados | `scripts/check_doc_examples.py` |
| C emitido ejecutado (R-01/R-05) | compilar y ejecutar `programa_confianza.sexp`, comparar `stdout=-1` (capacidad inválida sin clave: fallo cerrado) | `python3 scripts/check_generated_c_examples.py` |

**No declaradas ✅ sin evidencia vigente:** codegen de ADTs (`estructura`/`variante`/`modelo`), codegen completo de servicios/red y eventos, NVM lazy on-read, backend SPIR-V/GPU y certificaciones EAL7/DO-178C/ASIL-D (objetivos, no implementación). Si un commit histórico parece contradecir esto, prevalece el test ejecutable de la tabla.

Si una capacidad nueva entra en esta tabla, añade primero su test y verifica que falla al romperla.

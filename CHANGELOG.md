# Changelog

> **Versión publicada:** `v2.0.0` (rompimiento de sintaxis: CNL → S-exp). Release con binarios, SBOM y atestación. Hoja de ruta abierta: [issue #23](https://github.com/DevPlusBTC/sil/issues/23).

## Unreleased

### Agregado — `(yield)` y fibras reales en C99
- **`(yield)`**: forma 25 S-exp + `Operacion::Yield`. C99 `sil_fibra_yield();`. Scheduler real `sil-rt/src/fiber.c` (`sil_sched_crear(1)`/`sil_sched_spawn`/`sil_sched_ejecutar`/`sil_sched_destruir`; round-robin; `(yield)` no termina; `silc build` no standalone: enlazar `sil-rt/src/fiber.c` + `sil-rt/include/sil_fiber.h`). **WASM rechaza `(yield)`.** `CerrarCanal` no inserta `(yield)`, no reordena, no desbloquea. Pruebas ejecutables: `test_sched_gen` (`ABab`), `cerrar_canal_orden`, `test_fiber`, `cerrar_canal_emite_destruir`, `mil_canales_se_cierran`; `yield_emite_sil_fibra_yield` (subcadena, no cuenta solo).

### Agregado — `(close-chan CANAL)`
- **`(close-chan CANAL)`**: nueva forma S-exp + IR `Operacion::CerrarCanal`; el backend C99 emite `sil_canal_destruir_`, que libera la ranura para reciclaje. WASM es no-op documentado (el runtime host posee el pool). Pruebas: `cerrar_canal_emite_destruir` (RED/GREEN) y `mil_canales_se_cierran` (1.000 canales creados/cerrados). Sintaxis 23→24 formas.

### Agregado — `silc check --json`
- Salida machine-readable por archivo: `{"ok": bool, "file": string, "error": string|null}`; en fallo sale con exit `1` sin mezclar texto humano en stdout. Pruebas RED/GREEN: `check_json_ok`, `check_json_failure`.

### Corregido — validación de capacidades en el C emitido
- **`validar cap`**: el C emitido pasa ahora el recurso y el permiso de la solicitud a `sil_cap_validar_`, en vez de `(0, 0)`, y corta la ejecución cuando la validación falla. Prueba de regresión: `validar_cap_usa_recurso_y_permiso_y_corta` falla antes del cambio. Como consecuencia, `programa_confianza` sin `SIL_CAP_KEY` imprime `-1` (fallo cerrado) en vez de `42`.

### Agregado — verificación del C emitido
- **Verificación del C emitido**: `scripts/check_generated_c_examples.py` compila y **ejecuta** el C generado y compara `stdout` contra `examples/sexp/expected/*.stdout`. Se conecta al CI ligero. Prueba de regresión: cambiar el golden a `99` hace fallar el script con exit 1.

### Cambiado — migración S-exp (PR #1-#3)
- **Frontend**: eliminados `lexer.rs` y `parser.rs` de CNL; Reader S-exp + AST Builder normativo en [`docs/SPEC-v2.md`](docs/SPEC-v2.md) (23 formas, 10 BinOp, 13 TipoDato). Los 14 ejemplos migran a `examples/sexp/`; quedan 0 archivos `.sil`.
- **Verificación**: `check_verifica_let` se extirpó porque dependía de Z3; se sustituyó por un test de IR que comprueba que `let` define un `ValueId` y que `prove` lo referencia, con prueba RED verificada.
- **SMT**: la CLI usa Z3 como fallback cuando los intervalos devuelven `Indecidible`; `z3` queda fijado en `=0.25.0` con `gh-release`/Z3 4.13.0 (cierra `RUSTSEC-2026-0295` y los advisories de `zip` heredados).
- **Documentación**: `ARCHITECTURE.md`, `docs/CAPABILITIES.md`, cuatro ADR y `scripts/check_doc_examples.py`; los ejemplos ejecutables de la docu se validan en CI.
- **CI Heavy**: 4 jobs verdes (smt, fuzz, reproducible, llvm); LLVM 17 con `libpolly-17-dev` y correcciones de `inkwell 0.4` en el backend.

### Corregido — runtime C
- **Canales**: `sil_channel_enviar` hacía SEGV en el primer envío. El macro
  `ATOMIC_CAS` pasaba *el valor* del puntero como dirección del valor esperado
  (`(void **)(old)` en vez de `&old`), así que `atomic_compare_exchange`
  desreferenciaba `NULL`. Reescritos SPSC/MPSC como anillo acotado con número de
  secuencia por ranura (Vyukov): memoria O(capacidad), cero reservas por
  mensaje, sin ABA, contrapresión real (`enviar` falla con el canal lleno) y
  cierre que permite drenar. `capacidad` deja de ignorarse (0 = 1024, se
  redondea a potencia de dos, tope 2^24).
- **Fibras**: cada `yield` reiniciaba la fibra (el scheduler reanudaba el
  contexto de `makecontext`, no el guardado por `swapcontext`), lo que producía
  un bucle infinito; además el scheduler siempre elegía la primera fibra lista
  (sin round-robin). Ahora el contexto propio es la única fuente de verdad y el
  reparto usa un cursor circular. TLS portable (`__thread`/`__declspec(thread)`)
  en lugar de `_Thread_local`, que no es C99 y `build.rs` compila con `-std=c99`.
- **Arenas**: se alineaba el tamaño en vez de la dirección (un `asignar(16, 16)`
  tras un `asignar(1, 8)` devolvía memoria desalineada); una petición cercana a
  `SIZE_MAX` desbordaba `usado + alineado` y devolvía un puntero dentro del
  bloque; tras `destruir` la siguiente asignación desreferenciaba `NULL`;
  `promover(a, a, …)` auto-enlazaba la lista (ciclo en `destruir`). Corregido con
  alineación sobre la dirección absoluta, guardas de desbordamiento, creación
  perezosa de bloque y guardas de `promover`.
- **Runtime C emitido (`silc-backend` `RUNTIME_ARENA`)**: `sil_arena_asignar_(a,
  n, 0)` calculaba `a = 0` y devolvía siempre el mismo puntero **sin reservar
  memoria**; tampoco alineaba ni comprobaba desbordamientos. Reescrito con el
  mismo contrato que el runtime nativo.
- **SHA-256/HMAC**: `sil_sha256(NULL, len>0, out)` retornaba sin escribir `out`
  (salida indefinida). Ahora emite digesto nulo determinista; `sha256_update`
  ignora mensajes nulos y `sil_hmac_sha256` rechaza clave nula con longitud.
- **Capacidades**: se aceptaba `permisos = 0` al solicitar y `requerido = 0` al
  validar (capacidad «vacía» que valida); la comprobación de bits desconocidos
  era redundante; la clave fijada se publicaba sin orden de memoria. Corregido.
- **Rust** (`silc-runtime`): `Channel::enviar` y `ChannelMPSC::enviar` filtraban
  la caja (`Box::into_raw` sin recuperación) cuando el envío fallaba por
  contrapresión o cierre. Ahora se recupera la propiedad y se libera.

### Corregido — E/S del runtime emitido (`RUNTIME_CONFIANZA`)
- `sil_io_leer_` ya no dimensiona con `fseek(SEEK_END)`+`ftell`: lee por trozos de
  4 KiB con crecimiento exponencial en la arena. Antes devolvía **vacío** en
  cualquier flujo no buscable (pipes, FIFOs, `/dev/stdin`, `/proc/*`), se limitaba
  a `long` (2 GiB en Windows) y gastaba 64 KiB de arena para un fichero vacío.
  Ahora tampoco distingue «vacío» de «error» a ciegas: comprueba `ferror`.
- `sil_io_escribir_` rechaza `datos.len < 0` (antes `(size_t)(-1)` pedía escribir
  2^64-1 bytes y leía fuera del buffer) y comprueba `fflush`/`ferror`/`fclose`,
  que es donde se detecta el disco lleno.
- `sil_red_recibir_t_` termina el contenido en 0 y reserva `len + 1`, igual que el
  resto de `SilTexto_` del runtime.

### Añadido — verificación de E/S, red y aio
- `silc-core/sil-rt/tests/test_aio.c` (6 casos): contrato de la E/S asíncrona
  POSIX (pread/pwrite), completación por callback solo en `procesar`, offsets,
  `max_eventos`, cola acotada de 256 con rechazo explícito al desbordar, errores
  como resultado negativo, `cancelar` como no-op declarado.
- `test_runtime_emitido.c` ampliado (13 casos): fichero pequeño/exacto/vacío/
  200 KiB/FIFO no buscable, escritura con permisos correctos e incorrectos,
  longitud negativa, **red loopback real** (enviar, recibir binario, recibir
  texto) y destino inalcanzable.

### Añadido — flujo de trabajo Git
- `CONTRIBUTING.md`: sección **«Flujo de trabajo con Git»** (trunk-based con
  ramas cortas): por qué no se commitea en `main` con el caso concreto de este
  repo (la CI solo se dispara con PR, los releases salen de tags con atestación,
  trazabilidad EAL7/DO-178C), excepciones aceptables, ciclo completo, convención
  de ramas y de mensajes por scope, tabla gates locales ↔ jobs de CI, rebase vs
  merge, squash/rebase/merge al integrar, protección de `main` recomendada y
  reglas anti-deriva.
- `scripts/pre-pr.sh`: ejecuta en local los gates de la CI con resultado
  **OK / FALLO / OMITIDO** (nunca cuenta una herramienta ausente como éxito).
  Salidas: 0 todo correcto, 1 algún fallo, 2 omisiones no permitidas. Flags:
  `--rapido`, `--completo` (feature `smt` + extensión VS Code),
  `--permitir-omitidos`, `--permitir-main`. Probado en los tres caminos.
- `.github/pull_request_template.md`: el PR pide evidencia (comando + salida),
  gates omitidos declarados, alcance y límites, y riesgos de compatibilidad.
- CI: el job `python-proto` se llamaba «python prototipo (31 tests)»; el conteo
  fijo se desfasaba con cada test nuevo. Ahora se llama «python prototipo
  (unittest)» y el número real lo mantiene `scripts/test_counts.py`.

### Añadido — verificación del runtime C
- `silc-core/sil-rt/tests/`: 40 casos y 222 comprobaciones escritas (≈4.700
  ejecutadas por los bucles) para arenas, canales (incluido SPSC de 200.000
  mensajes y MPSC 4P/1C con detección de duplicados y pérdidas), fibras,
  SHA-256/HMAC (vectores FIPS 180-4 y RFC 4231) y capacidades.
- `scripts/run_c_tests.sh`: compilación estricta de `sil-rt`
  (`-std=c99 -pedantic-errors -Wall -Wextra -Werror`), ejecución con
  AddressSanitizer/UBSan, pasada de ThreadSanitizer y `--bench` con medidas
  reproducibles (arena 3,5 ns/op; anillo 3,1 ns por par enviar+recibir).
- `scripts/extraer_runtime_c.py`: extrae *verbatim* el runtime C embebido en
  `silc-backend/src/c99.rs` (soporta raw strings y literales con escapes y
  continuaciones de línea) para compilarlo y ejecutarlo. Si el fuente Rust
  cambia de forma incompatible, la extracción falla.
- CI: job `runtime-c` (ubuntu-latest) y `scripts/**` añadido a los filtros de
  `paths`, que antes no disparaban CI al cambiar herramientas.
- `scripts/test_counts.py`: cuenta también los casos C y sincroniza la nueva
  fila/filas en README y WHITE_PAPER; modo `TEST_COUNTS_FAKE_RUST` para
  trabajar sin toolchain de Rust (documentado y nunca usado en CI).

### Corregido
- Backend C99: helpers `sil_le64`/`sil_le32` renombrados sin sufijo `_` (coinciden con sus llamadas en el runtime); etiquetas `blk_N` solo se emiten si son target de salto o bloque de entrada (evita `-Wunused-label`).
- Runtime Linux: `_GNU_SOURCE` definido antes de includes en `sil-rt/src/aio_linux.c` (expone `sigset_t`/`AT_FDCWD` para `liburing.h`).
- CI: `dtolnay/rust-toolchain@1.97.1` pinned en workflow (evita fallos transitorios de instalación de toolchain).

### Añadido
- `scripts/test_counts.py`: cuenta los tests reales (`cargo test --workspace
  --no-run --message-format=json` + `--list` por binario, más los `def test_` de
  los scripts Python) y reescribe los conteos en README, SPEC y WHITE_PAPER.
  `--check` falla si hay deriva; la CI lo ejecuta en el job de Linux.
- Sub-arenas cíclicas en `sil-rt` (`sil_arena_ciclo_*`): pila de 16 ciclos
  anidados, reclamo O(1) en bytes y contabilidad de bytes por ciclo. Cuatro
  tests FFI nuevos en `silc-runtime` (anidamiento, reclamo/reuso de offset,
  `reset`, no-op sin ciclo abierto). Las funciones estaban declaradas en
  `sil_arena.h` y sin definir en `arena.c` desde v0.1.0.

### Documentación
- `WHITE_PAPER` recupera las secciones que decían «ver versión anterior» (EBNF
  implementado, ADTs, contratos SMT, arenas) y corrige el estado real: eBPF y
  io_uring opt-in, TPM sólo Windows, fibras POSIX, sub-arenas cíclicas sin
  implementar, 167 tests.

### Corregido (v0.1.0)
- `silc build` emite una biblioteca (sin `main`/`start`) cuando la última tarea
  tiene parámetros, en vez de abortar.
- `silc run` detecta bibliotecas y falla con un mensaje claro.
- El flag `--cc` ya no se ignora y `--smt-timeout` exige un valor >= 1.
- El lexer acepta BOM UTF-8 y las invariantes constantes sin variables ya no
  abortan el compilador.
- El target de fuzz `fuzz_roundtrip` compila y cubre todas las sentencias.
- Workflow de release: flags válidos en Rust stable, atestación de procedencia
  de GitHub, SBOM CycloneDX y smoke test del binario publicado.

### Añadido
- Servidor LSP en Rust (`silc lsp`) con diagnósticos, completion y ciclo de vida.
- Extensión de VS Code que lanza `silc lsp`.
- Backend SMT con Z3; activo por defecto en el CLI y desactivable con `--no-default-features`.

### Eliminado
- `silc-lsp` (duplicado fuera del workspace, framing inválido).
- NVM y targets sin codegen (`SPIR-V`).

### Cambiado — runtime C: `sil_arena_promover` → `sil_arena_absorber`
- La promoción de bloques es a nivel de arena, nunca por objeto: `sil_arena_promover(origen, destino, ptr, tamanio)` ignoraba `ptr`/`tamanio`. Se sustituye por `sil_arena_absorber(origen, destino)`, cuya firma no admite puntero ni tamaño, y se elimina el alias no declarado `sil_arena_migrar_cero_costo`. Pruebas: `absorber_transfiere_bloques`, `absorber_es_idempotente_y_seguro`.

## 0.1.0 - Primera versión

### Crates del workspace
| Crate | Descripción |
|-------|-------------|
| silc-frontend | Lexer, parser y AST |
| silc-causal-ir | Causal-IR y verificación SMT |
| silc-backend | Backends C99, WASM y LLVM |
| silc-runtime | Arenas O(1), capacidades, fibras y canales |
| silc-contracts | Contratos compartidos (`require`/`ensure`) |
| silc-cli | CLI `silc` y servidor LSP |
| silc-test | Tests de integración |

### Componentes
- **CLI `silc`**: `check`, `build --target c99|wasm`, `emit-smt`, `run`, `lsp`
- **LSP**: diagnósticos, completion, hover, definición y formateador.
- **VS Code**: extensión con los comandos `sil.compile` y `sil.verify`
- **Tests**: workspace Rust completo + 31 tests del prototipo Python
- **Documentación**: `SPEC.md`, `WHITE_PAPER.md`, `API.md`, `USER_GUIDE.md`
- **CI**: fmt, clippy, tests, SMT, fuzz, reproducibilidad y release

### Instalación
```bash
# Desde el repositorio
cargo install --path silc-core/silc-cli

# Binarios precompilados (ver assets del release)
# Windows: silc-windows-x64.exe
# Linux: silc-linux-x64
# macOS: silc-macos-arm64
```

### Quick Start
```sil
definir tarea sumar(a: Entero64, b: Entero64) -> Entero64:
    asumir a > 0
    asumir b > 0
    demostrar a + b > 0
    retornar a + b
```

> Ejemplo CNL histórico del estado auditado; la sintaxis vigente es S-exp (`docs/SPEC-v2.md`).

```bash
silc check hola.sil
silc build hola.sil --target c99 -o hola.c
silc build hola.sil --target wasm -o hola.wasm
silc emit-smt hola.sil
```

# SIL - Semantic Intention Language

**Estado:** Fase 0 (Semilla) — **Frontend S-exp completo (25 formas, 10 BinOp, 13 TipoDato; paridad AST verificada contra CNL legacy) + IR de tareas + Intervalos (sound) + C99/WASM + Capacidades HMAC + Fibras (Win32 y ucontext) + Canales + E/S Async ✅ | Z3 (feature `smt`, opt-in) ✅ | CI: **build+test en ubuntu-22.04 (matriz ligera); binarios release en Linux/macOS/Windows** | LLVM: test pasa (job llvm-test) | SMT verifier: Verificación formal de invariantes, funciona con Z3 o backend de intervalos | eBPF e io_uring = opt-in (`SIL_EBPF=1`, `SIL_IO_URING=1`) | TPM 2.0 = sólo Windows | sub-arenas cíclicas ✅ (16 niveles, reclamo O(1)); NVM = persistencia verificable (`arena_nvm.c`, `tests_nvm`); migración = la arena destino absorbe todos los bloques del origen (`sil_arena_absorber`), no por objeto**

Lenguaje de sistemas de ultra alto rendimiento con verificación formal en tiempo de compilación. Elimina corrupción de memoria, desbordamientos de búfer, condiciones de carrera y comportamientos no definidos directamente durante la fase de compilación.

## 📊 Estado Real del Proyecto

| Métrica | Valor |
|---------|-------|
| **Tests Rust** | **210/210 ✅** |
| **Tests Python** | **0/0 ✅** |
| **Tests C (runtime)** | **59 casos / 337 comprobaciones ✅** |
| **Crates** | 7/7 compilan |
| **Líneas código** | ~15,000 Rust |
| **Estado real** | **Fase 0 (Semilla)** |
| **Próximo hito** | ADTs: lowering `estructura`/`variante` a struct + union etiquetada (pattern matching ya parseado) — [issue #23](https://github.com/DevPlusBTC/sil/issues/23) |

## Limitaciones conocidas

| Limitación | Alternativa |
|---|---|
| La última tarea con parámetros se emite como biblioteca (sin `main`) | Añadir una tarea principal sin parámetros al final |
| `generar` en C99 requiere tarea principal sin parámetros | Usar WASM o una principal sin parámetros |
| Los canales tienen capacidad acotada: `enviar` falla con el canal lleno | Dimensionar con `(canal N)` o drenar antes de enviar |
| Los canales aceptan `void *` no nulo; enviar `NULL` devuelve `false` | Enviar un puntero a un valor |
| SMT: timeout de 60 s por defecto en postcondiciones complejas | Ajustar `--smt-timeout`; simplificar `prove` |
| Sin stdlib/prelude | Definir los tipos base en cada archivo |
| Sin `silpm` / `silfmt` / `silup` | Usar `cargo build` + `silc` directo |
| LSP con completion, diagnósticos, hover, ir a definición y formateador | Integrado en silc lsp |

---

## Verificación en local

Un solo comando ejecuta los mismos gates que la CI antes de abrir un PR:

```bash
scripts/pre-pr.sh                 # todos los gates de la CI, en local
├─ fmt, clippy, cargo test        # gates de Rust (se omiten sin toolchain)
├─ scripts/run_c_tests.sh         # runtime C: estricto + ASan/UBSan + TSan
├─ tests Python                   # pytest si está, si no unittest
└─ test_counts.py --check         # los conteos de tests no se desfasan
```

Los gates que no se pueden ejecutar (p. ej. sin toolchain de Rust) se marcan
**OMITIDO**, nunca como éxito. Para trabajar solo el runtime:
`scripts/run_c_tests.sh` y `scripts/run_c_tests.sh --bench` (medidas
reproducibles de arena y canales).

El flujo de ramas, mensajes y evidencia que se espera en un PR está en
[`CONTRIBUTING.md`](CONTRIBUTING.md#flujo-de-trabajo-con-git).

Cubre arenas (alineación, desbordamiento, ciclos, promoción), canales SPSC/MPSC
(contrapresión, concurrencia real), fibras (round-robin, `yield`), SHA-256/HMAC
contra vectores FIPS 180-4 y RFC 4231, capacidades Zero-Trust y el runtime
embebido que `silc build --target c99` inyecta en cada programa.
Mapa capacidad → test: [`docs/CAPABILITIES.md`](docs/CAPABILITIES.md). Historial: [`CHANGELOG.md`](CHANGELOG.md).

## Instalación

```bash
git clone https://github.com/DevPlusBTC/sil.git
cd sil/silc-core
cargo build --release -p silc-cli
# Binario: silc-core/target/release/silc (silc.exe en Windows)
```

Las librerías `silc-frontend`, `silc-causal-ir`, `silc-backend` y `silc-runtime`
sí están publicadas en crates.io. MSRV: **1.88.0** (la CI usa 1.97.1).

## Uso Rápido

```bash
# Verificar un archivo SIL
silc check mi_servicio.sexp

# Compilar a C99
silc build mi_servicio.sexp --target c99 -o mi_servicio.c

# Compilar a WASM
silc build mi_servicio.sexp --target wasm -o mi_servicio.wasm

# Emitir script SMT-LIB2
silc emit-smt mi_servicio.sexp

# Emitir código Rust legible para auditoría humana
silc emit-rust mi_servicio.sexp -o mi_servicio.rs
```

## Ejemplo SIL

<!-- doc-example: requires-smt: contrato entre dos variables -->
```lisp
(task procesar_pago
  (params (monto i64) (saldo i64))
  (returns booleano)
  (body
    (assume (> monto 0))
    (assume (>= saldo monto))
    (let nuevo_saldo (- saldo monto))
    (prove (>= nuevo_saldo 0))
    (return verdadero)
    (restrictions
      (latencia_maxima baja)
      (gestion_memoria arena))))
```

## Pruebas

Ejecutar las pruebas del proyecto:

```bash
cargo test --workspace
```

---

## Estructura del Proyecto

```
silc-core/
├── silc-frontend/     # S-exp Reader + AST Builder  ✅
├── silc-causal-ir/    # Causal-IR + SMT (Intervalos; Z3 opt-in (`--features smt`))  ✅
├── silc-backend/      # Codegen C99, WASM; LLVM con feature `llvm` (validado en el job `llvm-test` de CI Heavy)  ✅
├── silc-runtime/      # Arenas O(1) + ciclos, Capacidades HMAC + TPM 2.0 + Scheduler Fibras + Canales  ✅
├── silc-cli/          # CLI + servidor LSP (`silc lsp`, JSON-RPC sobre stdio)  ✅
├── silc-contracts/    # Contratos compartidos  ✅
└── silc-test/         # Tests integración  ✅

silc-vscode/           # Extensión VS Code (cliente LSP; compila con `npm run compile`)  ✅
syntaxes/              # TextMate grammar para S-exp
examples/              # Ejemplos S-exp (valid/, invalid/, sexp/)
docs/                  # Documentación técnica
```

## Ecosistema (crates internos)

| Crate | Versión | Estado |
|-------|---------|--------|
| `silc-frontend` | 0.1.0 | ✅ S-exp Reader, AST Builder |
| `silc-causal-ir` | 0.1.0 | ✅ Causal-IR, SMT (Intervalos; Z3 opt-in (`--features smt`)) |
| `silc-backend` | 0.1.0 | ✅ Codegen C99, WASM |
| `silc-runtime` | 0.1.0 | ✅ Arenas O(1), Capacidades HMAC, TPM 2.0, Scheduler Fibras, Canales |
| `silc-cli` | 0.1.0 | ✅ CLI |
| `silc-contracts` | 0.1.0 | ✅ Contratos compartidos |
| `silc-test` | 0.1.0 | ✅ Tests integración |

## Licencia

MIT

## Contribución

Ver [CONTRIBUTING.md](CONTRIBUTING.md) — **disponible** 📋

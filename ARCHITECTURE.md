# Arquitectura de SIL

Este documento describe la estructura **actual** del compilador después de la migración S-exp. La gramática normativa está en [`docs/SPEC-v2.md`](docs/SPEC-v2.md); el estado de capacidades en [`README.md`](README.md) y [`docs/WHITE_PAPER.md`](docs/WHITE_PAPER.md).

## Principio de capas

Las dependencias apuntan hacia adentro:

```
silc-frontend  →  silc-causal-ir  →  silc-backend
        \              |                  |
         \             v                  v
          →      silc-contracts     silc-runtime (C + Rust)
                          \              /
                           v            v
                            silc-cli / LSP
```

- **`silc-frontend`**: Reader S-exp y AST Builder. No conoce IR ni backends. No quedan `lexer.rs`/`parser.rs` de CNL.
- **`silc-causal-ir`**: lowering a SSA, invariantes SMT, verificador de intervalos y backend Z3 opcional. Define el contrato entre lenguaje y emisión.
- **`silc-backend`**: C99, WASM y LLVM (`feature llvm`). Consume IR; no decide semántica.
- **`silc-contracts`**: tipos y mensajes compartidos entre capas.
- **`silc-runtime`**: arenas O(1), capacidades HMAC, fibras, canales y E/S; expuesto como C (`sil-rt/`) y biblioteca Rust.
- **`silc-cli`**: comandos `check`, `build`, `emit-smt`, `emit-rust`, `run`, `lsp`. Orquesta las capas; no implementa reglas del lenguaje.
- **`silc-test`**: tests de integración con el binario real.

## Fronteras y características opcionales

| Frontera | Regla |
|---|---|
| SMT | Intervalos siempre disponibles; Z3 es `feature smt` **opt-in** (`default = []`). La CLI usa Z3 como fallback ante `Indecidible`. |
| LLVM | `feature llvm` con LLVM 17 + `libpolly-17-dev`; validado en el job `llvm-test` de CI Heavy. |
| Runtime nativo | `eBPF` (`SIL_EBPF=1`) e `io_uring` (`SIL_IO_URING=1`) son opt-in; TPM 2.0 solo Windows. |
| Extensión | `silc-vscode` es cliente LSP sobre JSON-RPC/stdio; no contiene lógica del lenguaje. |

## Flujo de verificación

1. `scripts/pre-pr.sh` reproduce los gates locales y marca **OMITIDO** lo que no puede ejecutar (nunca lo cuenta como éxito).
2. CI ligero (`.github/workflows/rust.yml`): fmt, build+test en 3 OS, runtime C.
3. CI Heavy (`.github/workflows/ci-heavy.yml`): smt, fuzz, reproducible y llvm.
4. Release (`.github/workflows/release.yml`): audit + deny + reproducibilidad, binarios multiplataforma, SBOM y atestación de procedencia.

Una capacidad se documenta como ✅ solo si tiene un test que la ejecuta y falla al romperla (`CONTRIBUTING.md`, `docs/AUDITORIA.md`).

## Decisiones registradas

- [ADR-0001: migración CNL → S-exp](docs/adr/0001-migracion-a-sexpr.md)
- [ADR-0002: verificación SMT con intervalos y fallback Z3](docs/adr/0002-smt-intervalos-y-z3.md)
- [ADR-0003: LLVM 17 y Polly en CI](docs/adr/0003-llvm-17-y-polly.md)
- [ADR-0004: integración por PR y squash](docs/adr/0004-integracion-por-pr-y-squash.md)

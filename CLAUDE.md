# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working in this repository.

## SIL — Semantic Intention Language

Systems language with S-expression surface syntax and Spanish examples, with compile-time SMT verification. Compiles SIL → C99 / WASM / LLVM IR. Normative grammar: `docs/SPEC-v2.md`. Zero-cost arena memory, zero-trust capabilities (HMAC), fiber scheduler, lock-free channels, optional io_uring/eBPF.

## Commands

All Rust commands from `silc-core/`:

```bash
cargo build --workspace
cargo test --workspace                              # default features (interval SMT)
cargo test --workspace --features smt              # Z3 backend
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo run -p silc-cli -- check examples/sexp/sumar.sexp
cargo run -p silc-cli -- build examples/sexp/sumar.sexp --target c99 -o out.c
```

Single test: `cargo test -p silc-frontend -- test_name`

Python prototype tests eliminados (ver `scripts/test_counts.py`).

**Test-count sync** — CI `--check` fails on drift:
```bash
python3 scripts/test_counts.py            # rewrites README, SPEC.md, WHITE_PAPER.md
python3 scripts/test_counts.py --check    # fails if docs are stale
```

VS Code ext (`silc-vscode/`): `npm install && npm run compile`

Toolchain pinned to 1.97.1 (`rust-toolchain.toml`), MSRV 1.88.0. Use `--locked`.

## Pipeline

```
.sexp source
  │ silc-frontend  — reader S-exp + AST builder → AST
  ▼ silc-causal-ir — lower to SSA IR (slotmap); SMT verify contracts
      intervalos (default, pure Rust, sound/incomplete) | Z3 (feature `smt`, fallback via gh-release/Z3 4.13.0)
      SHA3-512 cache skips re-verification
  ▼ silc-backend — codegen: c99.rs, wasm.rs, llvm.rs (feature `llvm`)
  ▼ silc-runtime + sil-rt (C) — arenas, capabilities, fibers, channels, aio, ebpf
```

## Crate roles

| Crate | Role |
|-------|------|
| `silc-frontend` | S-exp reader + AST builder. `reader.rs`, `a_ast.rs`, `ast.rs`, `error.rs` (CNL lexer/parser eliminados) |
| `silc-causal-ir` | SSA lowering (`lower.rs`), IR nodes (`nodes.rs`), SMT (`smt.rs`) |
| `silc-backend` | C99, WASM, LLVM codegen |
| `silc-runtime` | Rust FFI to C runtime (`sil-rt/`) |
| `silc-cli` | `silc` binary: check, build, emit-smt, run, lsp |
| `silc-contracts` | `require`/`ensure`/`invariant` — used across all crates |
| `silc-test` | Integration tests, proptests, benches |

`sil-rt/` is plain C compiled via `silc-runtime/build.rs`. The C99 backend embeds its own arena runtime copy.

## Known gaps and how to verify them

Do not trust a capability claim without running its test. Current map:
`docs/CAPABILITIES.md`. Status matrix: `docs/WHITE_PAPER.md`.

- **SMT**: intervalos por defecto (sound/incompleto); Z3 solo con `--features smt` y como fallback. Cadenas `Indecidible` no son falsos negativos.
- **LLVM**: feature-gated, validado en el job `llvm-test` de `ci-heavy.yml`; no compila localmente sin LLVM 17.
- **WASM / ADTs / servicios**: los commits históricos de codegen no garantizan soporte vigente. Verifica con el comando de `docs/CAPABILITIES.md` antes de afirmar la capacidad.

## CI (`.github/workflows/`)

- `rust.yml` — fmt, build, test, clippy, C99 example validation (gcc/clang `-Werror`). Per-crate with `-j 1` to avoid OOM.
- `ci-heavy.yml` — SMT (Z3) tests, fuzzing (nightly + ASan), LLVM test, reproducibility. Nightly cron.
- `release.yml` — audit + deny + reproducibilidad, binarios multiplataforma, SBOM y atestación de procedencia; se dispara con tags `v*`.

## Conventions

- Comments: Spanish for SIL semantics, English for implementation details.
- Rust: `snake_case`, `UpperCamelCase`, 4-space indent. Public APIs documented.
- Conventional Commits: `feat:`, `fix:`, `test:`, `docs:`.
- Generated C must compile with `gcc -std=c99 -Wall -Wextra -Werror`.

## Docs

`docs/SPEC-v2.md` (gramática normativa S-exp), `docs/WHITE_PAPER.md` (matriz de estado), `docs/SPEC.md` (resumen implementado), `docs/API.md`, `docs/USER_GUIDE.md`, `docs/CAPABILITIES.md` (capacidad → test), `ARCHITECTURE.md`, `CHANGELOG.md` y `docs/adr/` (decisiones). `scripts/test_counts.py` sincroniza los conteos; los ejemplos ejecutables se validan con `scripts/check_doc_examples.py`.

## graphify

This project has a knowledge graph at graphify-out/ with god nodes, community structure, and cross-file relationships.

Rules:
- When graphify-out/graph.json exists, run `graphify query "<question>"` before your first grep, search or source-file read for a codebase question, and put this rule in every subagent prompt that explores code. Read raw files only for lines the graph or an earlier read already located. Use `graphify path "<A>" "<B>"` for relationships and `graphify explain "<concept>"` for focused concepts. When the answer is under a Markdown heading, `graphify section "<heading>"` prints that section's text, so the .md need not be opened. These return a scoped subgraph, usually much smaller than GRAPH_REPORT.md or raw grep output.
- If graphify-out/wiki/index.md exists, use it for broad navigation instead of raw source browsing.
- Read graphify-out/GRAPH_REPORT.md only for broad architecture review or when query/path/explain do not surface enough context.
- After modifying code, run `graphify update .` to keep the graph current (AST-only, no API cost).
- A committed graphify-out/graph.json is rewritten whole on every build, so a large diff to it in a pull request is expected. Do not flag it as churn or suggest skipping the graph rebuild or its hooks.

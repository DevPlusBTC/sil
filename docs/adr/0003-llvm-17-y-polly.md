# ADR-0003: LLVM 17 y Polly en CI

## Status
Accepted

## Date
2026-11-29

## Context
`inkwell 0.4.0` exige LLVM 17. El backend LLVM era código tras `#[cfg(feature = "llvm")]` que los gates locales no compilaban, así que sus errores solo aparecían en CI. Ubuntu 22.04 no publica LLVM 17 en sus repositorios y `llvm-sys` fallaba al no encontrar la biblioteca `Polly`.

## Decision
Instalar LLVM 17 desde `apt.llvm.org` y añadir `libpolly-17-dev`, con `/usr/lib/llvm-17/lib` en `ld.so.conf.d`. El job `llvm-test` de CI Heavy ejecuta build, tests y `clippy -D warnings` con `LLVM_SYS_170_PREFIX=/usr/lib/llvm-17`.

## Alternatives Considered

### LLVM del repositorio de Ubuntu (14/15)
- Pros: instalación trivial.
- Cons: versión incompatible con `inkwell 0.4`.
- Rejected: no compila.

### Omitir el job LLVM o marcarlo experimental
- Pros: CI más barato.
- Cons: deja el backend sin verificación y permite que errores de lifetimes y clippy se acumulen invisibles.
- Rejected: la capacidad se documentaría como ✅ sin test que la ejecute.

## Consequences
- Los errores `E0282`, `E0597`, `E0502` y cuatro `clippy` del backend se corrigieron guiándose por los mensajes del compilador, no por conjeturas.
- En Windows no hay `llvm-config` 17: los gates locales con `--features llvm` se declaran OMITIDO y la señal definitiva es CI.
- Tras la corrección, los 4 jobs de CI Heavy quedaron en verde.

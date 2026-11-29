# ADR-0002: Verificación SMT con intervalos y fallback Z3

## Status
Accepted

## Date
2026-11-29

## Context
El verificador de intervalos es *sound* pero incompleto: con asunciones del tipo `Var >= Var` no propaga la cota y devuelve `Indecidible`. El job SMT de CI necesitaba Z3, pero el job LLVM compila el mismo workspace sin la feature `smt`; un test CLI que exigía Z3 fallaba allí con «SMT no pudo decidir» por ausencia de capacidad, no por una violación real.

## Decision
Mantener intervalos como primer verificador y usar Z3 como fallback dentro de la CLI cuando el resultado es `Indecidible`. Fijar `z3 = "=0.25.0"` con `features = ["gh-release"]` y `Z3_SYS_Z3_VERSION=4.13.0` para evitar el Z3 vendored que exige GCC 13; `z3-sys 0.14.2` incorpora `zip 9.9.0` y cierra los advisories heredados. No exigir la variable `SIL_USE_Z3`.

## Alternatives Considered

### Exigir `SIL_USE_Z3=1` en todos los jobs
- Pros: explícito.
- Cons: acopla el resultado de tests a la presencia de DLLs de Z3 y a variables de entorno por job.
- Rejected: el fallo aparecía en un job que deliberadamente no compila Z3.

### Marcar el test con `#[cfg(feature = "smt")]`
- Pros: una línea.
- Cons: silencia la señal en configuraciones sin Z3 y deja la cobertura a un solo job.
- Rejected: la regla del repo es extirpar lo que no sirve, no parchearlo.

### Solo intervalos
- Pros: sin dependencia externa.
- Cons: incapaz de decidir propiedades válidas con relaciones entre variables.
- Rejected: reduce la verificación formal a casos triviales.

## Consequences
- `check_verifica_let` se extirpó; lo sustituye un test de IR que comprueba que `let` define un `ValueId` y que `prove` lo referencia, con RED demostrada al mutar `a_formula`.
- Z3 sigue siendo opt-in en `silc-cli` (`default = []`).
- Los advisories de `cargo audit` sobre `z3 0.20.2` se cerraron actualizando a `0.25.0` (`RUSTSEC-2026-0295`) y a `zip 9.9.0`; no se silenciaron con allows. `cargo audit` y `cargo deny` quedan en verde.

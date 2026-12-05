# ADR-0001: Migración de CNL a S-exp

## Status
Accepted

## Date
2026-11-29

## Context
El frontend CNL (lexer + parser propios) era la fuente de verdad del lenguaje, pero los ejemplos, tests y documentación divergían de él. Mantener dos sintaxis duplicaba la gramática, los spans y las tablas de errores, y hacía imposible una especificación normativa corta.

## Decision
Eliminar `lexer.rs` y `parser.rs` de CNL y adoptar S-exp como única sintaxis. `docs/SPEC-v2.md` pasa a ser la especificación normativa (23 formas, 10 BinOp, 13 TipoDato). Los 14 ejemplos migran a `examples/sexp/`; no quedan archivos `.sil` en el repo. La extensión es convención, no semántica: el reader ignora el sufijo del archivo.

## Alternatives Considered

### Mantener CNL y añadir S-exp como segundo frontend
- Pros: no rompe usuarios existentes.
- Cons: dos gramáticas, dos conjuntos de spans y dos rutas de error que sincronizar para siempre.
- Rejected: el costo de paralelismo supera el beneficio en un proyecto en Fase 0.

### Mantener solo CNL
- Pros: cero migración.
- Cons: la especificación normativa escrita en S-exp no coincide con el código ejecutable.
- Rejected: dejaría la documentación y el compilador apuntando a lenguajes distintos.

## Consequences
- Cambio rompiente: la versión propuesta es `v2.0.0`, no un parche.
- `docs/SPEC-v2.md` es la única referencia normativa; no hay un documento aparte de «estado implementado» (el estado vive en `README.md`).
- Todo inicio rápido y release notes deben usar `.sexp`.
- La migración quedó cubierta por tests de integración y por la paridad AST verificada contra el legacy antes de borrarlo.

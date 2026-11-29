# ADR-0004: Integración por PR y squash en `main`

## Status
Accepted

## Date
2026-11-29

## Context
La CI se dispara con PRs hacia `main`; los releases se cortan de tags `v*` con atestación de procedencia y SBOM, y cuatro crates están publicados en crates.io. Un commit directo en `main` rompe el tronco antes de la verificación y deja una release potencialmente no despublicable.

## Decision
Ramas cortas con nombre `<tipo>/<tema>`, commits Conventional Commits, `scripts/pre-pr.sh` antes de empujar, PR con evidencia reproducible y squash merge cuando la matriz completa esté verde. Los tags `v*` solo se crean desde un `main` ya verde.

## Alternatives Considered

### Commit directo en `main`
- Pros: rápido.
- Cons: la verificación llega después de romper el tronco; imposibilita `git bisect` limpio.
- Rejected: el costo de una reversión quirúrgica sobre historial replicado es alto.

### Merge commit para cada PR
- Pros: conserva cada commit de trabajo.
- Cons: historial menos lineal y más difícil de revertir de un solo cambio.
- Rejected: se reserva para líneas de largo recorrido, no para ramas de horas.

## Consequences
- PR #3 se integró como `5dbf364` y todos los checks del squash se reverificaron sobre ese SHA, no sobre el HEAD del PR.
- La evidencia del PR incluye comandos y códigos de salida; «funciona en local» no se acepta.
- Un fallback: ante fallo de CI se añade un commit nuevo en la misma rama; nunca se reescribe el PR para tapar el fallo.

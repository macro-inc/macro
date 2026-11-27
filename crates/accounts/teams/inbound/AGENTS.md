# teams_inbound

## What it is

Part of `teams` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `teams_core`.
- Used by: the `teams` facade and composition roots.

## Checks

- `cargo check -p teams_inbound --all-features --tests`

`TeamHttpError` owns the HTTP projection of core errors. Authorization
extractors, program refusal, status codes and JSON mappings remain here.
The concrete SDK aliases bind core traits without moving provider calls here.

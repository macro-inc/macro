# crm_inbound

## What it is

Part of `crm` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `crm_core`; local transparent HTTP errors own response mapping.
- Existing extractor PostgreSQL tests retain their original axum gate and
  use the real provider through a dev-dependency on `crm_outbound`.
- Used by: composition roots.

## Checks

- `cargo check -p crm_inbound --all-features --tests`

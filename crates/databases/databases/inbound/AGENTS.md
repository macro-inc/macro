# databases_inbound

## What it is

Part of `databases` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `databases_core`.
- Used by: the `databases` facade and composition roots.

## Scope

- Owns HTTP routers, AI tools, and transport-local database/query errors.
- Preserve typed receipts, refusal bodies, status codes, and trace fields;
  storage and entity policy remain in core services.

## Checks

- `cargo check -p databases_inbound --all-features --tests`
- `cargo test -p databases_inbound --all-features`

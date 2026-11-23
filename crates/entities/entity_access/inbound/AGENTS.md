# entity_access_inbound

## What it is

Part of `entity_access` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `entity_access_core`.
- Verify credentials and classify identity-less internal services here; pass
  the corresponding typed target to core receipt policy. Keep acting-user and
  bot paths on their existing scoped access checks.
- Used by: the `entity_access` facade and composition roots.

## Checks

- `cargo check -p entity_access_inbound --all-features --tests`

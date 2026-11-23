# project_inbound

## What it is

Part of `project` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `project_core`.
- Used by: the `project` facade and composition roots.

- HTTP response rendering wraps domain failures in `InitiativeApiError`;
  public handlers retain their domain result types and route adapters forward
  the same extractors in the same order.

## Checks

- `cargo check -p project_inbound --all-features --tests`

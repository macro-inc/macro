# gtm_invite_inbound

## What it is

Part of `gtm_invite` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `gtm_invite_core`.
- Used by: the `gtm_invite` facade and composition roots.

## Checks

- `cargo check -p gtm_invite_inbound --all-features --tests`

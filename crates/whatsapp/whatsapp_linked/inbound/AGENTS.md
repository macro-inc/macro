# whatsapp_linked_inbound

## What it is

Part of `whatsapp_linked` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `whatsapp_linked_core`.
- Used by: the `whatsapp_linked` facade and composition roots.

## Checks

- `cargo check -p whatsapp_linked_inbound --all-features --tests`

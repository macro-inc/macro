# whatsapp_linked_outbound

## What it is

Part of `whatsapp_linked` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `whatsapp_linked_core`.
- Used by: the `whatsapp_linked` facade and composition roots.

## Checks

- `cargo check -p whatsapp_linked_outbound --all-features --tests`

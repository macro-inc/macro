# universal_input_outbound

## What it is

Part of `universal_input` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `universal_input_core`.
- Used by: the `universal_input` facade and composition roots.

## Checks

- `cargo check -p universal_input_outbound --all-features --tests`

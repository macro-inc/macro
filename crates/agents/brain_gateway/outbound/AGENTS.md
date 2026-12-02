# brain_gateway_outbound

## What it is

Part of `brain_gateway` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `brain_gateway_core`.
- Used by: the `brain_gateway` facade and composition roots.

## Checks

- `cargo check -p brain_gateway_outbound --all-features --tests`

# agent_mailbox_outbound

## What it is

Part of `agent_mailbox` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_mailbox_core`.
- Used by: the `agent_mailbox` facade and composition roots.

## Checks

- `cargo check -p agent_mailbox_outbound --all-features --tests`

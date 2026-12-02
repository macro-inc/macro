# agent_mailbox_inbound

## What it is

Part of `agent_mailbox` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `agent_mailbox_core`.
- Used by: the `agent_mailbox` facade and composition roots.

## Checks

- `cargo check -p agent_mailbox_inbound --all-features --tests`

# agent_session_realtime_outbound

## What it is

Part of `agent_session_realtime` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `agent_session_realtime_core`.
- Used by: the `agent_session_realtime` facade and composition roots.

## Checks

- `cargo check -p agent_session_realtime_outbound --all-features --tests`

# agent_session_realtime_core

## What it is

Part of `agent_session_realtime` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Checks

- `cargo check -p agent_session_realtime_core --all-features --tests`

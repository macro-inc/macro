# teams_outbound

## What it is

Part of `teams` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `teams_core`.
- Used by: the `teams` facade and composition roots.

## Checks

- `cargo check -p teams_outbound --all-features --tests`

Keep SQLx enum/link-share mirrors private and convert to public core types
before applying policy. Query texts and fixture bytes are public contracts.
Deletion test fixtures use the real `clear_team` registry proof and fail
before deletion if a fixture unexpectedly owns content.

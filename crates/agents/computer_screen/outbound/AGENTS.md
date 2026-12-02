# computer_screen_outbound

## What it is

Part of `computer_screen` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `computer_screen_core`.
- Used by: the `computer_screen` facade and composition roots.

## Checks

- `cargo check -p computer_screen_outbound --all-features --tests`

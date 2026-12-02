# onboarding_outbound

## What it is

Part of `onboarding` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `onboarding_core`.
- Used by: the `onboarding` facade and composition roots.

## Checks

- `cargo check -p onboarding_outbound --all-features --tests`

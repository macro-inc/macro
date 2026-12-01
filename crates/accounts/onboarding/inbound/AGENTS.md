# onboarding_inbound

## What it is

Part of `onboarding` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `onboarding_core`.
- Used by: the `onboarding` facade and composition roots.

## Checks

- `cargo check -p onboarding_inbound --all-features --tests`

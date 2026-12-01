# referral_outbound

## What it is

Part of `referral` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `referral_core`.
- Used by: the `referral` facade and composition roots.

## Checks

- `cargo check -p referral_outbound --all-features --tests`

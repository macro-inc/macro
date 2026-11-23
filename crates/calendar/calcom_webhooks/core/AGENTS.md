# calcom_webhooks_core

## What it is

Part of `calcom_webhooks` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p calcom_webhooks_core --all-features --tests`

Owns the unchanged HMAC-SHA256 verification, event parsing and booking policy. No analytics or HTTP dependency.

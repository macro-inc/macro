# jev_classifier_outbound

## What it is

Part of `jev_classifier` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `jev_classifier_core`.
- Used by: the `jev_classifier` facade and composition roots.

## Checks

- `cargo check -p jev_classifier_outbound --all-features --tests`

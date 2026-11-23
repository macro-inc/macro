# calcom_webhooks_outbound

## What it is

Part of `calcom_webhooks` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `calcom_webhooks_core`.
- Used by: the `calcom_webhooks` facade and composition roots.

## Checks

- `cargo check -p calcom_webhooks_outbound --all-features --tests`

Implements AnalyticsSink using the existing analytics client. Event payloads and policy inputs stay unchanged.

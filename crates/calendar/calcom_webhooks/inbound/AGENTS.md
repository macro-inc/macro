# calcom_webhooks_inbound

## What it is

Part of `calcom_webhooks` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `calcom_webhooks_core`.
- Used by: the `calcom_webhooks` facade and composition roots.

## Checks

- `cargo check -p calcom_webhooks_inbound --all-features --tests`

Owns the raw-body limit, signature header extraction and HTTP error mapping. CalApiError wraps the single core CalError; the public handler retains its domain result.

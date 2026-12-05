# calcom_webhooks_core

The domain: models, ports and services. No I/O. Family guide: [`calcom_webhooks`](../AGENTS.md).

## Map

- `models`: Core domain models for cal.com webhook processing.
- `ports`: Port definitions for the cal.com integration.
- `service`: Cal.com webhook service implementation.

## Checks

Owns the unchanged HMAC-SHA256 verification, event parsing and booking policy. No analytics or HTTP dependency.

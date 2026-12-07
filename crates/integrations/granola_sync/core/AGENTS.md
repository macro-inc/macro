# granola_sync_core

The domain: models, ports and services. No I/O. Family guide: [`granola_sync`](../AGENTS.md).

## Map

- `models`
- `ports`
- `service`

## Boundaries

- Connector-backed reconciliation tests belong to outbound; core plan tests
  use only scheduling facts and keep the plan private.

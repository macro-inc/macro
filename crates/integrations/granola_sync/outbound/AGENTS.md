# granola_sync_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`granola_sync`](../AGENTS.md).

## Map

- `accounts`
- `api`: The REST adapter translates Granola meeting-note objects into call resources.
- `pg_repo`
- `rollout`: Per-user rollout of history backfill through the backend feature flags.
- `signature`

## Boundaries

- Connector adapters retain the unified connector contract, including
  its shared fake for adapter and reconciliation tests.

# ai_usage_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`ai_usage`](../AGENTS.md).

## Map

- `composition`: The Postgres usage recorder and journal.
- `config`: Startup flags read from the process environment.
- `pg_financial_usage_repo`: Append-only Postgres financial evidence, separate from the mutable analytics adapter.
- `pg_tracking_repo`: Durable observational journal, isolated from financial admission and settlement.
- `pg_usage_repo`: Postgres-backed storage adapter for AI usage and pricing.

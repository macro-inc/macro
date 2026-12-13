# email_backfill_outbound

The Postgres adapter behind the core's port. Family guide: [`email_backfill`](../AGENTS.md).

## Map

- `PgBackfillJobStore` and `Error` (`lib.rs`): implements `BackfillJobStore`.
- `get`, `insert`, `update`: the job queries, named as the port's methods.

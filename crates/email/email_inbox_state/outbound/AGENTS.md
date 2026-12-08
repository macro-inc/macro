# email_inbox_state_outbound

The Postgres adapter behind the core's ports. Family guide: [`email_inbox_state`](../AGENTS.md).

## Map

- `PgInboxState` (`lib.rs`): implements both ports; failures are `Error::Internal`.
- `settings`, `sync_tokens`: the queries, named as the ports' methods.

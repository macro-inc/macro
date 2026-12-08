# email_thread_summary_outbound

The Postgres adapter behind the core's port. Family guide: [`email_thread_summary`](../AGENTS.md).

## Map

- `PgThreadSummaries` (`lib.rs`): implements `ThreadSummaryReader`.
- `summary`: the summary query; its tests share `fixtures/get_thread_summary_info.sql`
  with `email_db_client`'s message tests, so a fixture change goes to both.

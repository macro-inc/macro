# email_links_outbound

Part of `email_links`: `PgEmailLinks`, the Postgres adapter for every
`email_links_core` port, and the writes that run on the caller's connection
(`upsert_link`, `upsert_gmail_history`, `delete_marked_link`). Family guide:
[`email_links`](../AGENTS.md).

## Map

- `pg_email_links`: The pool-backed adapter.
- `reads`, `writes`, `upsert`: Statements over `email_links`.
- `link_history`: Statements over `email_links_history`.
- `histories`: Statements over `email_gmail_histories`.
- `error`: `EmailLinksError`.

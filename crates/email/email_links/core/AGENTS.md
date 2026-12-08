# email_links_core

Part of `email_links`: the ports over connected inboxes (`LinkReads`,
`InboxDirectory`, `LinkWrites`, `LinkHistory`, `GmailHistories`) and the read
models they return. No I/O. Family guide: [`email_links`](../AGENTS.md).

## Map

- `models`: Inbox summaries returned by `InboxDirectory`.
- `ports`: The ports `email_links_outbound::PgEmailLinks` implements.

# email_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`email`](../AGENTS.md).

## Map

- `invitation_pg`: Email-owned display snapshots.
- `read_receipts_pg`: Postgres persistence for message open tracking.
- `sqs_enqueuer`: The SQS adapter for the email domain's message enqueuer port.
- `mailbox_pg`: Postgres implementation of durable mailbox stream and reconciliation leases.
- `message_flags_pg`: PostgreSQL statements for the read and starred flag rules.
- `scheduled_delivery_pg`: Statement adapters for durable delivery and retained deletion.

- Recovery scans at most 1,000 disconnected links per page and queues at most
  100 deletes under the sweep advisory lock, respecting IMAP and unknown effects.
  Commit the page before advancing its cursor. Purge deletes the link before its
  queued delete effects so a concurrent sweep cannot leave recovery work behind.

- `mailbox_pg::label_refresh` publishes existing labels under inbox and label locks;
  revisions fence superseded leases, and durable cursors advance after queue acceptance.
  Pending deletion or stale authorization refuses publication.

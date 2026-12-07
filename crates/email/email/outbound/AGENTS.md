# email_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`email`](../AGENTS.md).

## Map

- `invitation_pg`: Email-owned display snapshots.
- `read_receipts_pg`: Postgres persistence for message open tracking.
- `sqs_enqueuer`: The SQS adapter for the email domain's message enqueuer port.
- `mailbox_pg`: Postgres implementation of durable mailbox stream and reconciliation leases.
- `label_state_pg`: PostgreSQL statement adapters for label-state rules.
- `scheduled_delivery_pg`: Statement adapters for durable delivery and retained deletion.

- `mailbox_pg::label_refresh` publishes existing labels under inbox and label locks;
  revisions fence superseded leases, and durable cursors advance after queue acceptance.
  Pending deletion or stale authorization refuses publication.

# email_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`email`](../AGENTS.md).

## Map

- `invitation_pg`: Email-owned display snapshots.
- `read_receipts_pg`: Postgres persistence for message open tracking.
- `sqs_enqueuer`: The SQS adapter for the email domain's message enqueuer port.
- `mailbox_pg`: Postgres implementation of durable mailbox stream and reconciliation leases.
- `label_state_pg`: PostgreSQL statement adapters for label-state rules.
- `scheduled_delivery_pg`: Statement adapters for durable delivery and retained deletion.

- `mailbox_pg::publish_label_name` locks inbox authorization and updates only
  an existing user label; a pending delete or stale generation refuses it.

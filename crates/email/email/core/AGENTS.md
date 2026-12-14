# email_core

The domain: models, ports and services. No I/O. Family guide: [`email`](../AGENTS.md).

## Map

- `activity`: Event-to-activity mappings for this domain.
- `calendar_invitation_parser`: Bounded ICS normalization.
- `crm_population`: coalesced requests, try-once team admission and bounded
  retries on a dedicated FIFO queue. Backfill forwards legacy contact and policy
  messages without reading a mailbox or taking a slot; inbox sync and provider
  projections request populations through their queue ports. Postcommit sends
  bypass pending claims; lost coalesced live hints are recovered from stored mail.
- `event_forward`: Forward one of the viewer's calendar events by email, as a guest whose organizer does not let them add guests…
- `events`: Kafka event models for the `macro.email` topic.
- `focus`: Focus: which inbox threads deserve the owner's attention.
- `followup`: Email-owned capabilities used by conditional reminders.
- `forwarded_attachments`: Authorize source inboxes when registering and delivering forwarded attachments.
- `invitation_extraction`: Display extraction at ingestion; errors in calendar content never reject mail.
- `invitation_import`: Add an event someone shared by email to the viewer's own calendar.
- `invitation_resolution`: Derive calendar identities from an authorized thread's saved snapshots.
- `invitations`: Saved calendar invitation use cases with their dependencies composed once.
- `mailbox`: Durable mailbox enumeration independent from provider-specific notifications.
- `message_body`: One message's stored bodies, after inbox access or a shared-thread view check.
- `message_labels`: Optimistic message-label batches, provider-write compensation and read/starred flags (label rules: [`email_labels`](../../email_labels/AGENTS.md)).
- `message_reads`: Synced message and thread reads with their legacy access and pagination policies.
- also: `markdown_body`, `models`, `read_receipts`, `recent_inbox`, `senders`, `shared_thread_replies`, `assembler`, `ports`, `scheduled`, `scheduled_delivery`, `send_attempt`, `service`, `draft_attachments`, `attachment_cleanup`, `attachment_access`, `message_source`, `inbox_entitlement`, `inbox_link_completion`, `draft_transfer`, `signature_settings`, `backfill_jobs`, `crm_cleanup`, `telemetry_capture`, `soup`, `trace_context`

- Treat an inbox with a disconnect or deletion timestamp as `Removing` before every other sync status; retain it for status displays and exclude it from usable inbox choices.

- Keep removal recovery default-off through `RemovalRecovery`. Enabled, failed
  Microsoft subscription cleanup stops blocking after 30 minutes (each attempt
  is bounded at two minutes inside the three-minute claim lease); sent deletes
  remain durable with a 1-hour to 24-hour resend backoff. Other effects keep their
  existing prerequisites. `email.lifecycle.effect` records each attempt/outcome.

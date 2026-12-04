---
pr: 11689
title: "fix(email): read the message an Outlook notification names right away"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_e2e"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-24c14322582272ee5c0ed9e9eb06c057806b935af455540cb42f5999cc768522.json"
  - ".sqlx/query-c0a0a83bc95a222051d01feb4224a4bbe0ed65f364f20bc4b5466cbc71f2b67e.json"
  - ".sqlx/query-cc790d511f1f1434b3890600e4f00bcc6dcdd869a38d17ee7fd22c2967608558.json"
  - ".sqlx/query-edd4adf5c1f9977f9074cd87080a175eb30f7474768aab1e8cfe287fe246c083.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/commands.rs"
  - "crates/email/src/domain/mailbox/drafts.rs"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/mailbox/retry.rs"
  - "crates/email/src/domain/mailbox/retry/test.rs"
  - "crates/email/src/domain/mailbox/settings.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/domain/mailbox/watches.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/notified_reads.rs"
  - "crates/email/src/outbound/mailbox_pg/watches.rs"
  - "crates/email/src/outbound/mailbox_pg/watches/test.rs"
  - "crates/email_e2e/src/macro_services.rs"
  - "crates/macro_db_client/migrations/20261120201736_email_message_reconciliation_from_notification.down.sql"
  - "crates/macro_db_client/migrations/20261120201736_email_message_reconciliation_from_notification.up.sql"
  - "crates/macro_db_client/migrations/20261120201737_email_message_reconciliation_live_queued_index.down.sql"
  - "crates/macro_db_client/migrations/20261120201737_email_message_reconciliation_live_queued_index.up.sql"
  - "crates/macro_db_client/migrations/20261120212422_email_sync_streams_link_import_rounds_index.down.sql"
  - "crates/macro_db_client/migrations/20261120212422_email_sync_streams_link_import_rounds_index.up.sql"
  - "docs/runbooks/outlook-sync.md"
  - "infra/stacks/monitoring/monitors/outlook-sync.ts"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/outlook.rs"
  - "services/email_service/src/api/outlook/test.rs"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/lib.rs"
  - "services/email_service/src/mailbox_sync_worker.rs"
  - "services/email_service/src/mailbox_sync_worker/test.rs"
  - "services/email_service/src/outlook_flags.rs"
  - "services/email_service/src/outlook_flags/test.rs"
  - "services/email_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(email): read the message an Outlook notification names right away

[#11689](https://github.com/macro-inc/macro/pull/11689), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

New Outlook mail reached the app minutes after Graph notified us. A notification for the `me/messages` subscription only woke every folder of its mailbox, and each folder then waited its turn in the claim line every Outlook folder of every mailbox shares on the sync loops. That line runs minutes long because the loops also poll every finished folder every two minutes. Message reads, on the other hand, take live work before import work and wait for nothing. Graph's notification already names the changed message (`resourceData.id`, an immutable id, since every Graph request asks for them), so the message can go straight to that faster queue.

## Fix

- The webhook parses `resourceData.id` into `WatchNotification::message`.
- With `NotifiedMessageReads` on, `accept_notification` also queues that message as live reconciliation work in its existing transaction (`queue_notified_message`): one bounded `INSERT ... ON CONFLICT`, with `from_notification = true` and the notification's time and trace, so `outlook.notification_lag_ms` and the webhook's trace carry through.
- The switch follows the PostHog service flag `enable-outlook-notified-message-reads`, which the API server reads once a minute through `outlook_flags::run`. The live-pass flag of the pubsub workers now reads through the same loop. A missing key or a failed read leaves the switch off.
- A message read by id follows the folder delta's rules:
  - Nothing is queued while any folder of the mailbox is in its import round. Its pages queue import work there, and a live read of an old, unstored message would raise a new-mail notification.
  - A notified message in a folder the catalog does not list (hidden, or created since the last discovery) that is not stored settles as `unsynced` without being stored, since no folder page would list it. A stored one is read as its folder's page would read it.
  - Everything else (drafts, junk, deleted items, attachments, contacts, notifications) is the same reconcile and projection path the delta's rows take.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

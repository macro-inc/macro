---
pr: 8794
title: "fix(email): list Outlook sends in Sent at once and stop false alarms"
date: 2026-10-25
area: "email"
crates:
  - "email"
  - "web"
paths:
  - ".sqlx/query-bb0b99d700013bacc3e9f31ae8d671891363fa936c05fd07ea90755b9677a123.json"
  - "apps/web/src/features/email-compose/queued-send-status.test.tsx"
  - "apps/web/src/features/email-compose/queued-send-status.tsx"
  - "apps/web/src/lib/queries/email/server-sends.test.ts"
  - "apps/web/src/lib/queries/email/server-sends.ts"
  - "crates/email/src/outbound/email_pg_repo/send_attempt.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test/delivery_status.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test/sent_view.rs"
severity: user-facing
source: backfilled
---

# fix(email): list Outlook sends in Sent at once and stop false alarms

[#8794](https://github.com/macro-inc/macro/pull/8794), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

QA found three problems with Outlook sends. A sent message stayed out of Sent until the provider copy synced. The routine `confirming` stage read as "Delivery unconfirmed". The delivery status panel opened when nothing was pending.

## Fix

The Sent view lists threads that have `latest_outbound_message_ts`, which the thread projection takes from the sent messages' `internal_date_ts`. `confirm_sent` marked the message sent but kept the draft's date. That date is empty for a Macro draft and stale for a synced one. `confirm_sent` now sets `internal_date_ts` to the send time, so the thread joins Sent in the same transaction and sorts by when it was sent. The next sync replaces the date with the one from Graph.

A `confirming` Outlook draft now reads as Sending while the coordinator still owns it (state `pending` or `running`). After `UNCERTAIN_WAIT`, about 10 minutes, a stuck confirmation reads as Delivery unconfirmed. A real `send_unknown` still reads as Delivery unconfirmed. So does a submission that left the coordinator for another reason, such as revoked access, because Outlook may have delivered it and a resend would duplicate it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/queued-send-status.test.tsx`
- `apps/web/src/lib/queries/email/server-sends.test.ts`

## Prior art

_not recorded_

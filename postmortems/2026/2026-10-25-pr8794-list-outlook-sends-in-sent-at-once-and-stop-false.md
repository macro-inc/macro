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
source: enriched
---

# fix(email): list Outlook sends in Sent at once and stop false alarms

[#8794](https://github.com/macro-inc/macro/pull/8794), merged 2026-10-25.

## Symptom

Outlook sends could be absent from Sent until the provider copy synced. The UI also showed a premature unconfirmed status or an empty delivery panel.

## Root cause

`confirm_sent` left the draft's empty or stale `internal_date_ts`, which drives Sent projection. The status logic treated a normal confirming attempt as unconfirmed.

## Fix

`mailbox_pg/drafts.rs` stamps the send time into the message date when confirming it. The polling and status UI distinguish active confirmation from an abandoned submission and avoid presenting an empty panel.

## How it was found

QA reported delayed Sent entries, false unconfirmed status, and a panel opening with nothing pending.

## Prevention

`crates/email/src/outbound/mailbox_pg/drafts/test/sent_view.rs` covers Sent visibility. `apps/web/src/lib/queries/email/server-sends.test.ts` and `apps/web/src/features/email-compose/queued-send-status.test.tsx` cover polling and status behavior.

## Prior art

None found.

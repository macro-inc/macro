---
pr: 11433
title: "fix(email): unlock cancelled rejected outlook schedules"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "web"
paths:
  - ".sqlx/query-fe364197af9ffb296a26b4d066b7f01360db86c8e8b5e6ec902672a08adfe73d.json"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/scheduled-failure.spec.ts"
  - "apps/web/tests/email-e2e/ways-send-reply.spec.ts"
  - "crates/email/src/domain/scheduled.rs"
  - "crates/email/src/outbound/email_pg_repo/scheduled.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test/delivery_status.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): unlock cancelled rejected outlook schedules

[#11433](https://github.com/macro-inc/macro/pull/11433), merged 2026-11-19.

## Symptom

After cancelling a rejected Outlook schedule, the message returned to Drafts but the composer remained locked.

## Root cause

Cancellation removed the delivery schedule but left the draft's definitive `send_rejected` failure state in place.

## Fix

When cancelling a definitively rejected Outlook schedule, clear the error and make the unsent draft pending again in `email_pg_repo/scheduled.rs`. Keep the stricter behavior for submitted or ambiguous deliveries.

## How it was found

A repeated browser scenario reproduced the locked Subject field after cancelling the schedule.

## Prevention

Add delivery-state coverage in `crates/email/src/outbound/mailbox_pg/drafts/test/delivery_status.rs`.

## Prior art

None found.

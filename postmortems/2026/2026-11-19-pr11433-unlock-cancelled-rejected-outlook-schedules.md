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
source: backfilled
---

# fix(email): unlock cancelled rejected outlook schedules

[#11433](https://github.com/macro-inc/macro/pull/11433), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Outlook keeps a definitive send rejection on the draft so the composer can
offer Retry send. Cancelling that schedule removed the delivery and moved
the message back to Drafts, while the retained rejection kept the composer
locked.

| Service revision | Subject assertion failures | Passed | Chromium interruptions | Pre-assertion timeouts | Queue emulator unavailable | Other |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Main `581012f44a7` | 66 | 0 | 0 | 0 | 30 | 0 |
| Fix `c5bf60a831c` | 0 | 96 | 0 | 0 | 0 | 0 |

After the queue emulator restarted, a fresh 30-run main batch reached the Subject assertion and failed it in all 30 runs.

## Fix

- Clear the rejection in the same transaction that removes the schedule.
  Keep the provider draft checkpoint for ordinary draft synchronization.
- Gate AC-915 on cancelling the rejected schedule, saving an edit to the
  original draft, and reopening it from Drafts. Cover a stale retry and
  preserve the rejection of cancellation during active submission.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/scheduled-failure.spec.ts`
- `apps/web/tests/email-e2e/ways-send-reply.spec.ts`

## Prior art

_not recorded_

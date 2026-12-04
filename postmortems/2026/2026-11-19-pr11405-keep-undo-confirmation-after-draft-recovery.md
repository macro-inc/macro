---
pr: 11405
title: "fix(email): keep Undo confirmation after draft recovery"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/email-send-journal.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/send-queue.test.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-send3-queue.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep Undo confirmation after draft recovery

[#11405](https://github.com/macro-inc/macro/pull/11405), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Recovery can restore a cancelled draft and remove its send from the journal
before Undo reads the cancellation. A failed status request then makes Undo
report failure after the draft has already been restored.

| Browser revision | Failed at the success notice | Passed | Chromium interruptions | Pre-assertion timeouts | Other |
| --- | ---: | ---: | ---: | ---: | ---: |
| Main `d12a8d6fd79` | 8 | 62 | 20 | 6 | 0 |
| Fix `97d16f06f11` | 0 | 86 | 8 | 2 | 0 |

Main fresh attempts had 1 notice failure, 23 passes, 0 Chromium interruptions, 2 pre-assertion timeouts, and 0 other failures.

## Fix

- Write an attempt receipt in the same transaction as draft restoration and
  send removal. Use the existing metadata store and the account and session
  fence. Keep the latest 64 unread receipts per account.
- Consume the receipt when Undo needs it and preserve the service status check
  when the receipt is unavailable.
- Check this outcome with status reads blocked. Exercise STC-032 separately by
  refusing the browser write that requests cancellation and verifying the send
  remains open on the service.

Created with Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/local-draft-store.test.ts`
- `apps/web/src/lib/queries/email/send-queue.test.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-send3-queue.spec.ts`

## Prior art

_not recorded_

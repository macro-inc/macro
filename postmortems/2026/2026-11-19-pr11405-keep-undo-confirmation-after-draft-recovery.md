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
source: enriched
---

# fix(email): keep Undo confirmation after draft recovery

[#11405](https://github.com/macro-inc/macro/pull/11405), merged 2026-11-19.

## Symptom

Undo could report failure after recovery had already restored the canceled draft.

## Root cause

The recovery transaction removed the send journal row before Undo saw it, leaving the subsequent status request as the only confirmation.

## Fix

`email-send-journal.ts` records a bounded, account-scoped receipt in the restoration transaction. `send-queue.ts` consumes the receipt to confirm Undo and falls back to service status if needed.

## How it was found

Repeated browser runs failed on the success notice even though draft restoration had completed.

## Prevention

`apps/web/src/lib/queries/email/local-draft-store.test.ts`, `send-queue.test.ts`, and `apps/web/tests/email-e2e/states-send3-queue.spec.ts` cover the receipt path and unavailable status reads.

## Prior art

None found.

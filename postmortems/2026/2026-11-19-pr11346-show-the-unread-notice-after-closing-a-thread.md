---
pr: 11346
title: "fix(email): show the unread notice after closing a thread"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/thread-read-adapter.ts"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-email-read-state.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-thread-toasts.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): show the unread notice after closing a thread

[#11346](https://github.com/macro-inc/macro/pull/11346), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Mail closes the inline thread when the envelope or title menu marks it unread. Per-call mutation callbacks are lost when the view closes. When a read is already in flight, the mutation queue can also accept the unread write before sending it. Treating queue admission as success displays a premature notice and leaves a later refusal unreported.

All 96 baseline runs on main at `9507c2147041` missed the expected post-close notice. The observer-only head `d67c978d4f78` passed both direct cases and failed both controlled queue cases. It showed success before a held unread write completed and showed no failure after a held write was refused.

The combined head `3d03726afff5` passed 96/96 Chromium runs. Each of the four notice cases ran 24 times with two workers and zero retries.

## Fix

- Register unread notice and error callbacks on the mutation so they can run after the thread closes.
- Observe the queued unread write by its mutation ID and report its final result while keeping the thread close immediate.
- Cover envelope success and a refused title-menu write, both directly and behind a deliberately held opening read.

Created with Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/read-state-graphql.test.tsx`
- `apps/web/tests/email-e2e/ledger/manifest/thread.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-thread-toasts.spec.ts`

## Prior art

_not recorded_

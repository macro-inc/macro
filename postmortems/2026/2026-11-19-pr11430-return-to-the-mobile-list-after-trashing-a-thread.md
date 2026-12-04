---
pr: 11430
title: "fix(email): return to the mobile list after trashing a thread"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/EmailBlockAdapter.test.tsx"
  - "apps/web/src/features/block-email/EmailBlockAdapter.tsx"
  - "apps/web/tests/email-e2e/ledger/manifest/organise.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-elsewhere-surfaces.spec.ts"
  - "apps/web/tests/email-e2e/states-organise-title.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): return to the mobile list after trashing a thread

[#11430](https://github.com/macro-inc/macro/pull/11430), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

On a phone, Delete in a thread's title menu moved the message to Trash
while leaving the thread open. On the `a342fad8bcd` web bundle, the
Outlook Mail case failed 96/96 times and the Gmail and Outlook Search
cases failed 24/24 times at the return-to-list assertion. The provider
Trash assertion passed in each run. On `95e7d9ba9c3`, Mail passed 96/96
and Search passed 24/24, with zero retries.

## Fix

The touch email block supplies Delete's existing Back callback when
the current entry records the list that Back will expose. Mobile web
uses the preceding history entry. Native panels receive the mobile
stack's Back handle and compare the source with the pane behind them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/EmailBlockAdapter.test.tsx`
- `apps/web/tests/email-e2e/ledger/manifest/organise.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-elsewhere-surfaces.spec.ts`
- `apps/web/tests/email-e2e/states-organise-title.spec.ts`

## Prior art

_not recorded_

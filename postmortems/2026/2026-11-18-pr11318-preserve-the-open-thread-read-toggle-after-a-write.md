---
pr: 11318
title: "fix(email): preserve the open thread read toggle after a write"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/thread-read-adapter.ts"
  - "apps/web/tests/email-e2e/harness/ways-organise.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/organise.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/states-organise-header.spec.ts"
  - "apps/web/tests/email-e2e/states-thread-toasts.spec.ts"
  - "apps/web/tests/email-e2e/ways-organise-mark.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): preserve the open thread read toggle after a write

[#11318](https://github.com/macro-inc/macro/pull/11318), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

After `u` marked a thread unread in the reading pane, the mailbox held the thread unread but its envelope and title menu lost **Mark as read**. The optimistic update refreshed the thread source and triggered a reset intended for switching to another thread.

The four Chromium cases ran 24 times each with two workers and zero retries. All 96 runs on main at `616f3d087b13` failed at the expected toggle assertion. All 96 passed with this change at `18bf851a35f9`.

## Fix

- Reset the open thread's read controls when the thread ID changes. Updates to the same thread keep the current toggle.
- Enable the browser regressions for reading again from the envelope and title menu, offering the right action when switching threads, and showing the outcome of a successful or refused read.

Created with Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/harness/ways-organise.ts`
- `apps/web/tests/email-e2e/ledger/manifest/organise.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/states-organise-header.spec.ts`
- `apps/web/tests/email-e2e/states-thread-toasts.spec.ts`
- `apps/web/tests/email-e2e/ways-organise-mark.spec.ts`

## Prior art

_not recorded_

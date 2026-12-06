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
source: enriched
---

# fix(email): preserve the open thread read toggle after a write

[#11318](https://github.com/macro-inc/macro/pull/11318), merged 2026-11-18.

## Symptom

Marking an open thread unread could leave the envelope and title menu without a Mark as read action.

## Root cause

A reactive reset in `thread-read-adapter.ts` observed updates to the thread source, so an optimistic write reset state meant to persist for that thread.

## Fix

Key the reset on the thread ID in `createThreadReadAdapter`. Updates to the same thread retain the current toggle.

## How it was found

_not recorded_

## Prevention

Enable browser coverage for repeated reads and thread switches in `ways-organise-mark.spec.ts`, `states-organise-header.spec.ts`, and `states-thread-toasts.spec.ts`.

## Prior art

None found.

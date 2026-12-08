---
pr: 1825
title: "fix(email): Invalidate thread cache on scheduled send"
date: 2026-03-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/queries/email/thread.ts"
severity: user-facing
source: enriched
---

# fix(email): Invalidate thread cache on scheduled send

[#1825](https://github.com/macro-inc/macro/pull/1825), merged 2026-03-06.

## Symptom

Scheduling a new email could leave the thread's message cache stale.

## Root cause

Only the reply composer invalidated the thread cache after scheduling. The shared mutation in `queries/email/thread.ts` had no thread ID to invalidate.

## Fix

The shared mutation accepts an optional thread ID and invalidates that thread's messages after a successful schedule. `BaseInput.tsx` and `Compose.tsx` provide the ID from the current thread or saved draft.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

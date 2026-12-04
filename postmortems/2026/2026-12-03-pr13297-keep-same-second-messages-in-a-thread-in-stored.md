---
pr: 13297
title: "fix(email): keep same-second messages in a thread in stored order"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/core/thread-messages.test.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.test.ts"
severity: user-facing
source: enriched
---

# fix(email): keep same-second messages in a thread in stored order

[#13297](https://github.com/macro-inc/macro/pull/13297), merged 2026-12-03.

## Symptom

An open email thread could show messages from the same second in reverse storage order or reorder them as pages arrived.

## Root cause

The comparator returned equality for same-second timestamps and for some mixed received and sent timestamps, retaining descending server page order on ties.

## Fix

Sort in `selectThreadMessages` by the shared message time and break ties by the stored ID. This gives pagination and optimistic messages a consistent chronological order.

## How it was found

_not recorded_

## Prevention

Add ordering cases in `features/email-thread/core/thread-messages.test.ts` and update thread state and navigation tests.

## Prior art

None found.

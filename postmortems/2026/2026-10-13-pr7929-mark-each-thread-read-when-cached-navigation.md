---
pr: 7929
title: "fix(email): mark each thread read when cached navigation keeps the view mounted"
date: 2026-10-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.tsx"
severity: user-facing
source: backfilled
---

# fix(email): mark each thread read when cached navigation keeps the view mounted

[#7929](https://github.com/macro-inc/macro/pull/7929), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The debounced read marker fires once, on mount. When the next thread's data is already cached, `EmailThreadLoadGate` never passes through a loading state, so the marker stays mounted with the new thread id and never fires for it. Threads opened from cached data, for example with j/k in the inline detail view, stay unread.

Key the marker by thread id so each thread gets its own debounce. The body is not remounted.

Split out of #7042, where prewarming makes cached navigation the common case.

Testing: the new `EmailThreadLoadGate` test fails on main (`expected [ 'a' ] to deeply equal [ 'a', 'b' ]`) and passes here; Biome passes. Not reproduced in the running app.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx`

## Prior art

_not recorded_

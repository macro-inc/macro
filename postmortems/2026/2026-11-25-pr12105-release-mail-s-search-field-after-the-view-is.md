---
pr: 12105
title: "fix(email): release Mail's search field after the view is torn down"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
severity: user-facing
source: backfilled
---

# fix(email): release Mail's search field after the view is torn down

[#12105](https://github.com/macro-inc/macro/pull/12105), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Leaving Mail could fail the split router's navigation commit with `TypeError: Cannot read properties of null (reading '1')`, after which navigation stays broken. Mail's search field (desktop header and touch search page) registers with the view and, on unmount, cleared that registration by writing a signal from its `onCleanup`. That write happens while Solid is still disposing the view: it marks memos that depend on the search state stale, and a later cleanup that reads one of them re-runs the owner being disposed. That owner is then disposed a second time, which empties the cleanup list Solid is still iterating.

## Fix

- Release the search-field registration in a microtask, once the teardown has finished. The release still only clears the field it registered, so a field remounted in the same commit keeps its registration.
- A test that leaves Mail with the real view provider and header mounted; it throws the production error without the fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-search-navigation.test.tsx`

## Prior art

_not recorded_

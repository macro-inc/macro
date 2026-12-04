---
pr: 12177
title: "fix(email): tell Mail its search field closed after the view is torn down"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
severity: user-facing
source: backfilled
---

# fix(email): tell Mail its search field closed after the view is torn down

[#12177](https://github.com/macro-inc/macro/pull/12177), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Leaving Mail with its search field open still fails the navigation ("Split router could not commit a navigation", `Cannot read properties of null (reading '1')`). When the search field unmounts, it reports closed and unfocused. Since #12040, Mail's search memos read whether the field is open. Writing to them during the teardown makes them stale while their owner is still being cleaned up. A later cleanup that reads one then disposes that owner a second time. #12105 deferred the field's release but missed this write.

## Fix

- `ListHeaderSearch` now reports closed and unfocused after the teardown that unmounts it, not during it.
- A Mail test leaves the view with the search field open. It throws without the fix and passes with it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListHeader.test.tsx`
- `apps/web/src/features/email-view/email-search-navigation.test.tsx`

## Prior art

_not recorded_

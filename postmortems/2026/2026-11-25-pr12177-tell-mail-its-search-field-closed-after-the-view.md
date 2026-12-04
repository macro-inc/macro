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
source: enriched
---

# fix(email): tell Mail its search field closed after the view is torn down

[#12177](https://github.com/macro-inc/macro/pull/12177), merged 2026-11-25.

## Symptom

Leaving Mail with its search field open could fail to commit the split navigation with a
null-read error.

## Root cause

 `ListHeaderSearch` reported closed and unfocused inside its teardown. That invalidated
Mail search memos while their owner was being cleaned up and allowed a later cleanup to
dispose it again.

## Fix

`apps/web/src/components/view-shell/ListHeader.tsx` reports closed and unfocused after
the unmount teardown has finished. The containing view can complete its navigation
before receiving the updates.

## How it was found

A Mail regression threw when it left the view with the search field open.

## Prevention

`apps/web/src/components/view-shell/ListHeader.test.tsx` verifies deferred callbacks.
`apps/web/src/features/email-view/email-search-navigation.test.tsx` covers leaving Mail
with search open.

## Prior art

- [#12040](https://github.com/macro-inc/macro/pull/12040): Makes Mail search memos depend on the field's open state.
- [#12105](https://github.com/macro-inc/macro/pull/12105): Defers a related search field teardown operation.

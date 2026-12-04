---
pr: 1107
title: "fix(subscription): Invalidate user info after trial signup"
date: 2026-01-21
area: "subscription"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
severity: user-facing
source: enriched
---

# fix(subscription): Invalidate user info after trial signup

[#1107](https://github.com/macro-inc/macro/pull/1107), merged 2026-01-21.

## Symptom

The subscription panel continued to show the old trial status after trial signup completed.

## Root cause

`BasePathComponent` in `Root.tsx` handled `subscriptionSuccess=true` without invalidating the cached user info query.

## Fix

Call `invalidateUserInfo()` in the subscription success handler. Refetching user info lets the panel display the updated trial status.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

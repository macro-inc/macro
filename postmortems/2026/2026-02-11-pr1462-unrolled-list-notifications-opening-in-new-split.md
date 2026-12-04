---
pr: 1462
title: "fix: unrolled list notifications opening in new split on mobile"
date: 2026-02-11
area: "repo"
crates: []
paths:
  - "js/app/packages/notifications/notification-navigation.ts"
severity: user-facing
source: enriched
---

# fix: unrolled list notifications opening in new split on mobile

[#1462](https://github.com/macro-inc/macro/pull/1462), merged 2026-02-11.

## Symptom

_not recorded_

## Root cause

`openSplitIfNotOpen` called `createNewSplit` directly for notification targets.

## Fix

`notification-navigation.ts` uses `openWithSplit` with `preferNewSplit: true`. The target is still requested as active, and split placement goes through the normal opening logic.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

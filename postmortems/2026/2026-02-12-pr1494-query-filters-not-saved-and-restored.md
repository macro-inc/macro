---
pr: 1494
title: "fix(soup): query filters not saved and restored, notifications opening in new split"
date: 2026-02-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
  - "js/app/packages/notifications/notification-navigation.ts"
severity: user-facing
source: backfilled
---

# fix(soup): query filters not saved and restored, notifications opening in new split

[#1494](https://github.com/macro-inc/macro/pull/1494), merged 2026-02-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Adds saving the query filters when navigating away from the list and restoring them when you come back. This fixes the issue where you might come back to the view correctly but the query is fetching all items
- Fixes notifications opening in new split. Now they only open in new split if you're holding shift

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 4447
title: "fix(notifications): keep notification list expanded across soup row remounts"
date: 2026-07-02
area: "notifications"
crates: []
paths:
  - "js/app/packages/entity/src/components/CollapsibleList.tsx"
  - "js/app/packages/entity/src/extractors-notification/mobile-notification-stacks.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
severity: user-facing
source: backfilled
---

# fix(notifications): keep notification list expanded across soup row remounts

[#4447](https://github.com/macro-inc/macro/pull/4447), merged 2026-07-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The notification "Show N more" list kept its expanded state in a local signal, so any notification-driven soup refetch remounted the row and snapped it back to collapsed. Persists the expand choice per entity so it survives the remount.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

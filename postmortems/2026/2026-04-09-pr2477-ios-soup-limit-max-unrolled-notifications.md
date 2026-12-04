---
pr: 2477
title: "fix[ios-soup]: limit max unrolled notifications"
date: 2026-04-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
  - "js/app/packages/entity/src/entity.ts"
  - "js/app/packages/entity/src/extractors-notification/index.ts"
  - "js/app/packages/entity/src/extractors-notification/mobile-notification-stacks.tsx"
severity: user-facing
source: enriched
---

# fix[ios-soup]: limit max unrolled notifications

[#2477](https://github.com/macro-inc/macro/pull/2477), merged 2026-04-09.

## Symptom

Expanded notification stacks in iOS Soup could show too many notification rows.

## Root cause

_not recorded_

## Fix

`ListEntity.tsx` moves the mobile notification row and stack layout into `mobile-notification-stacks.tsx`. The mobile stack rendering limits the number of expanded rows.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

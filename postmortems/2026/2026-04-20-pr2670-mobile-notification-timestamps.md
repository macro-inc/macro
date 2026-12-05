---
pr: 2670
title: "fix[mobile]: notification timestamps"
date: 2026-04-20
area: "unknown"
crates: []
paths:
  - "js/app/packages/entity/src/extractors-notification/mobile-notification-stacks.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-timestamp.tsx"
  - "js/app/packages/entity/src/utils/timestamp.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: notification timestamps

[#2670](https://github.com/macro-inc/macro/pull/2670), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

The mobile notification stack rendered the entity timestamp and reserved a fixed-width time column.

## Fix

Render `NotificationTimestamp` for the stack in `mobile-notification-stacks.tsx` and use an automatically sized time column. Add a condensed relative timestamp option and select it on mobile.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

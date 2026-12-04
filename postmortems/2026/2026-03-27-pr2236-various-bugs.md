---
pr: 2236
title: "fix(channels): various bugs"
date: 2026-03-27
area: "channels"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/posthog.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): various bugs

[#2236](https://github.com/macro-inc/macro/pull/2236), merged 2026-03-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixes jump to message flickering because of scroll direction calculation
- Fixes other scroll calculations
- Removes shift and prepend handling
- Fixes the unviewed messages logic which was causing the "New messages" button to not be dismissed
- Adds an equalsFn check to the `useFeatureFlag` memo to prevent over running dependents when the `featureFlags` channel changes due to posthog interval refresh

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

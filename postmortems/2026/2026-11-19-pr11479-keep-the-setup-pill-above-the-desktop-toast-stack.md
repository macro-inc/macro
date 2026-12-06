---
pr: 11479
title: "fix(calendar): keep the setup pill above the desktop toast stack"
date: 2026-11-19
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SetupStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.test.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/toasts.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep the setup pill above the desktop toast stack

[#11479](https://github.com/macro-inc/macro/pull/11479), merged 2026-11-19.

## Symptom

A desktop toast could cover the calendar setup pill and intercept clicks intended for it.

## Root cause

The toast region and `SetupStatus` placed controls in the same bottom-right corner without sharing their occupied space.

## Fix

Publish the visible stack's inset in `ToastRegion.tsx` and add it to the pill's bottom offset. Keep the pill at its normal position once the stack is gone.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/Toast/ToastRegion.test.tsx` and `features/calendar-view/components/SetupStatus.test.tsx` cover stack measurement and pill placement.

## Prior art

None found.

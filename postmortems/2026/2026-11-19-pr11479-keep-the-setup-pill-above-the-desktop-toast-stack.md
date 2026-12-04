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
source: backfilled
---

# fix(calendar): keep the setup pill above the desktop toast stack

[#11479](https://github.com/macro-inc/macro/pull/11479), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

The calendar view's setup pill (for example "Calendar for <address> stopped
syncing" with Reconnect) sits in the calendar's bottom-right corner. The
app-wide prompt for the same inbox opens in the desktop toast stack in that
same corner, so the toast hid the pill and a click aimed at the pill landed on
the toast.

## Fix

The toast stack now says how much of the corner it uses, and the pill moves up
by that much. This is the same pattern as the phone's bottom bar, which
publishes `--mobile-content-inset-bottom` for content that must stay clear of
it.

```
no toast                          a prompt open
┌─────────────────────┐           ┌─────────────────────┐
│                     │           │        [pill]       │
│                     │           │  ┌───────────────┐  │
│              [pill] │           │  │ toast stack   │  │
└─────────────────────┘           └──┴───────────────┴──┘
--desktop-toast-inset-bottom: 0   = stack height + its 1.25rem offset
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/SetupStatus.test.tsx`
- `apps/web/src/lib/core/component/Toast/ToastRegion.test.tsx`

## Prior art

_not recorded_

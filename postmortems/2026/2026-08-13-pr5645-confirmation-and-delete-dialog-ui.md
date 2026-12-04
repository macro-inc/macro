---
pr: 5645
title: "fix(ui): confirmation and delete dialog ui"
date: 2026-08-13
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/app/split-layout/layout.ts"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/components/ui/components/ConfirmDialog.tsx"
  - "apps/web/src/components/ui/components/DeleteDialog.tsx"
  - "apps/web/src/components/ui/components/ImperativeDialog.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/features/calendar/CalendarPage.tsx"
  - "apps/web/src/features/calendar/calendar-view.tsx"
  - "apps/web/src/features/calendar/events/EventComposer.tsx"
  - "apps/web/src/features/calendar/events/EventDetailsPopover.tsx"
  - "apps/web/src/features/calendar/events/useOpenEventComposer.ts"
  - "apps/web/src/index.css"
severity: user-facing
source: backfilled
---

# fix(ui): confirmation and delete dialog ui

[#5645](https://github.com/macro-inc/macro/pull/5645), merged 2026-08-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Updates the ui for the `ConfirmDialog`
- Adds a new generic `DeleteDialog` component to unify rendering of all delete confirmation actions with support for a confirmation phrase
- Adds onClose callback support for popover splits
- Adds confirm before deleting events and before closing the event composer
- Updates the styling for the danger variant of `Button`

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`

## Prior art

_not recorded_

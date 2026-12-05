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
source: enriched
---

# fix(ui): confirmation and delete dialog ui

[#5645](https://github.com/macro-inc/macro/pull/5645), merged 2026-08-13.

## Symptom

Calendar events could be deleted without confirmation, and the event composer could
close without a prompt.

## Root cause

The calendar popover used the standard close path without a close-request callback, and
calendar delete actions lacked a shared confirmation dialog.

## Fix

`apps/web/src/components/app/split-layout/layoutManager.ts` lets a popover handle a
close request and call an idempotent completion callback. The calendar uses confirmation
before deleting or closing the composer. `apps/web/src/components/ui/components/`
updates `ConfirmDialog` and adds a shared `DeleteDialog` with optional phrase matching.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/layoutManager.test.ts` adds coverage for
the popover close callback.

## Prior art

None found.

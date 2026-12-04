---
pr: 7510
title: "fix(calendar): keep event composer dropdowns open on click"
date: 2026-10-06
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "apps/web/src/components/app/split-layout/tests/PopoverSplitRenderer.test.tsx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar/components/composer/EventComposerPopoverPortal.tsx"
  - "apps/web/src/features/calendar/components/composer/EventDateTimeInputs.tsx"
  - "apps/web/src/features/calendar/components/composer/EventDateTimeRangeFields.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/components/composer/RecurrenceBuilder.tsx"
  - "apps/web/src/features/property/editors/popover/EditorPopover.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep event composer dropdowns open on click

[#7510](https://github.com/macro-inc/macro/pull/7510), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calendar event dropdowns could disappear immediately after a click because their menus mounted outside the composer dialog's focus boundary, while local date/time menus could be clipped by the panel. Keep composer menus inside the modal's portal scope, remove clipping around nested time menus, and let the modal primitives dismiss menus before the composer on Escape. Add regressions for dialog interaction and Escape handling, and update the browser verification guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/PopoverSplitRenderer.test.tsx`
- `apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx`

## Prior art

_not recorded_

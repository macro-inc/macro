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
source: enriched
---

# fix(calendar): keep event composer dropdowns open on click

[#7510](https://github.com/macro-inc/macro/pull/7510), merged 2026-10-06.

## Symptom

Calendar composer dropdowns could close immediately after a click, and nested date or time menus could be clipped.

## Root cause

Menus mounted outside the dialog focus boundary or inside clipping layout. `PopoverSplitRenderer.tsx` also handled Escape at the split level.

## Fix

`EventComposerPopoverPortal.tsx` mounts nested menus within their dialog or popover scope, and the composer removes the clipping around nested controls. `PopoverSplitRenderer.tsx` removes its competing Escape hotkey so the modal primitives dismiss menus first.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/PopoverSplitRenderer.test.tsx` and `apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx` cover dialog interaction and Escape handling.

## Prior art

None found.

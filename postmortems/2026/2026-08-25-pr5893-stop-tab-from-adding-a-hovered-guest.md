---
pr: 5893
title: "fix(calendar): stop Tab from adding a hovered guest"
date: 2026-08-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): stop Tab from adding a hovered guest

[#5893](https://github.com/macro-inc/macro/pull/5893), merged 2026-08-25.

## Symptom

Pressing Tab in the calendar guests picker could add the contact under the pointer, even
when that contact did not match the typed prefix.

## Root cause

The open guests pill canceled Tab and dispatched an Enter key event to the input. Enter
committed the highlighted row.

## Fix

`apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx` removes the
Tab-to-Enter mapping from `EditableEventComposerGuestsPill`. Tab leaves the picker
through its normal keyboard behavior, and Escape still closes it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

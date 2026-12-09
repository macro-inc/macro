---
pr: 8654
title: "fix(calendar): make locked composer pills look and act disabled"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventDateTimeRangeFields.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): make locked composer pills look and act disabled

[#8654](https://github.com/macro-inc/macro/pull/8654), merged 2026-10-23.

## Symptom

Locked event composer fields looked interactive, and locked calendar or event-kind pills could open pickers.

## Root cause

The shared pill styles did not dim disabled controls or suppress pointer interaction, and `EventForm.tsx` did not apply the lock consistently.

## Fix

Calendar property and date-time pills use disabled styling and block pointer interaction. `EventForm.tsx` applies the detail lock to event kind and calendar as well.

## How it was found

_not recorded_

## Prevention

`EventForm.test.tsx` checks that the locked kind and calendar controls do not open a listbox.

## Prior art

- [#8557](https://github.com/macro-inc/macro/pull/8557): Enforced the event detail lock for guests without modify rights.

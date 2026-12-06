---
pr: 8544
title: "fix(calendar): stop the event composer from editing itself"
date: 2026-10-22
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
severity: user-facing
source: enriched
---

# fix(calendar): stop the event composer from editing itself

[#8544](https://github.com/macro-inc/macro/pull/8544), merged 2026-10-22.

## Symptom

Editing a calendar draft could crash with `RangeError: Maximum call stack size exceeded`.

## Root cause

The conferencing options memo produced a fresh array after every form state update. The select reasserted its value, and the form controller rewrote the same value, renewing the cycle.

## Fix

`EventPropertyPills.tsx` stabilizes the options array around the relevant inputs. `create-calendar-event-form-controller.ts` skips writes for unchanged fields.

## How it was found

The real form reproduced thousands of repeated edit callbacks from a single interaction.

## Prevention

`EventForm.test.tsx` and `EventPropertyPills.test.tsx` cover the feedback loop and option stability. `.agents/rules/web/solid.md` adds FE-58 for memo inputs.

## Prior art

- [#7461](https://github.com/macro-inc/macro/pull/7461): Made conference options depend on the selected provider and introduced the reactive loop.

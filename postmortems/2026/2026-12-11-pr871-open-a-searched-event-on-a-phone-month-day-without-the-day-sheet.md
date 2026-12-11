---
pr: 871
title: "fix(calendar): open a searched event on a phone Month day without the day sheet"
date: 2026-12-11
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar-view/components/PhoneMonthEvent.tsx"
  - "apps/web/src/features/calendar-view/components/month/MonthDaySheet.tsx"
  - "apps/web/src/features/calendar-view/primitives/create-phone-month.ts"
  - "apps/web/src/features/calendar-view/views/mobile/month-bars.tsx"
  - "apps/web/tests/functional/phone-month-focus.spec.ts"
  - "apps/web/tests/functional/phone-month-focus/fixture.tsx"
  - "apps/web/tests/functional/phone-month-focus/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-11-pr871-open-a-searched-event-on-a-phone-month-day-without-the-day-sheet.md"
severity: user-facing
source: written
---

# fix(calendar): open a searched event on a phone Month day without the day sheet

[#871](https://github.com/macro-inc/macro-internal/pull/871).

## Symptom

On a phone in Month, opening an event from Search left the day's sheet under
the event's details. Taps on the details' buttons did nothing, and once the
details closed the sheet and its blurred backdrop stayed over the calendar
until a reload: outside taps, Escape and swipes no longer closed it.

## Root cause

The focus-target effect in `month-bars.tsx`, which opens an event the calendar
was asked to show (from Search, a notification or a link), opened the day sheet
to find the event's row and anchor the details on it. Once the row rendered,
it closed the sheet again and opened the details. That close came as soon as
the sheet mounted, and the Corvu drawer stayed mid-transition
(`data-open`, `data-opening`, `data-transitioning`) with its scrim up while
Month's own state already said closed, so no later dismissal reached it.

## Fix

The effect now opens the details straight from the month's events, anchored
on the day's button (the anchor the details have used since #832), and never
opens the sheet on that path. Tapping a day still opens its sheet as before.
The sheet's `ref` prop and the rows' `data-calendar-month-event`
attribute, kept only for that row lookup, are removed.

## How it was found

Reproduced on dev while verifying #832: a Search result opened on a fresh
calendar load left both the day sheet and the details open, and a DOM
recorder showed the sheet stuck in its transition.

## Prevention

`tests/functional/phone-month-focus.spec.ts` mounts phone Month with a focus
target and checks that the details open on the day without the day sheet ever
mounting, also when the event loads after the target and when it falls on a
hidden weekend, and that tapping the day still opens its sheet and its row.
They fail before the fix: the sheet mounts, and its stuck scrim intercepts the
day tap.

## Prior art

- macro#9158: a MobileDrawer left offscreen with its blurred backdrop still
  blocking the app, from open state and snap point disagreeing; keep the
  drawer's open state and its owner's in step.
- macro#14948, macro#13608, macro#6975: a MobileDrawer stacked with another
  layer mis-attributes or swallows taps; the owner closes the sheet itself
  rather than relying on dismissal.
- macro#8712: the calendar focus target retries after a sync when the locator
  misses, so a focus effect runs several times and must stop once it has
  opened its target.

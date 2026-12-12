---
pr: 1315
title: "fix(calendar): focus the new event after replacing an Outlook event"
date: 2026-12-12
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/use-open-event-composer.ts"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/CalendarComposerEditor.tsx"
  - "apps/web/src/features/calendar/components/EventReplacementDialog.tsx"
  - "apps/web/src/features/calendar/core/event-replacement.ts"
  - "apps/web/src/features/calendar/queries/event-replacement-source.ts"
  - "apps/web/src/features/calendar/utils/composer-focus.test.ts"
  - "apps/web/src/features/calendar/utils/composer-focus.ts"
  - "apps/web/src/features/calendar/views/composer/StandaloneComposerActions.tsx"
  - "apps/web/src/features/calendar/views/event-replacement.tsx"
  - "apps/web/tests/functional/outlook-teams-focus.spec.ts"
  - "apps/web/tests/functional/outlook-teams-focus/fixture.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): focus the new event after replacing an Outlook event

[#1315](https://github.com/macro-inc/macro-internal/pull/1315).

## Symptom

After replacing an Outlook event to drop its Teams meeting, pressing Done in
the replacement dialog closed the editor and left keyboard focus on the
calendar container on desktop, and on the page on a phone, instead of on the
new event.

## Root cause

Closing the editor returns focus to the event it was opened from. The
replacement cancels that event, so its chip is gone by the time the editor
closes, and each host fell back: the desktop surface to its container, the
phone split to nothing. Nothing told the editor which event replaced it,
although the service returns the new event once the replacement completes.

## Fix

Done passes the new event's id from the completed replacement, and the editor
focuses that event's chip in the calendar it was opened from, preferring the
occurrence it was editing, once the editor has left the page and the calendar
draws it. It acts only while focus rests where a closing editor leaves it,
holds the chip for a second while closing sheets restore focus, and stops after
five seconds or at the person's next key or pointer press.

## How it was found

A keyboard walk of the replacement flow on dev while checking the fix that
keeps focus inside the replacement dialog.

## Prevention

`outlook-teams-focus.spec.ts` presses Done on desktop and taps it in the phone
sheet, with the new event drawn later and a chip of the same event outside the
calendar, and expects focus on the calendar's chip; both fail without the fix.
`composer-focus.test.ts` covers the scope, the preferred occurrence, the chip
the editor was opened from, the guard and time limits, and input ending the
wait.

## Prior art

- [#877](https://github.com/macro-inc/macro-internal/pull/877): keeps focus in
  the replacement dialog across its steps and hands it to Done; it never set
  where focus goes after Done closes the editor.
- [#605](https://github.com/macro-inc/macro-internal/pull/605): resolves the
  composer's return target lazily on close and falls back when its opener
  unmounted, the fallback this bug landed on.
- [#14774](https://github.com/macro-inc/macro/pull/14774),
  [#13735](https://github.com/macro-inc/macro/pull/13735) and
  [#542](https://github.com/macro-inc/macro-internal/pull/542): a dialog whose
  opener is gone must pick a surviving target itself; Kobalte restores focus
  only to a live trigger.

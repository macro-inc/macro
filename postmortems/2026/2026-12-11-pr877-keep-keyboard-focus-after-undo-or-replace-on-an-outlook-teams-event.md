---
pr: 877
title: "fix(calendar): keep keyboard focus after Undo or Replace on an Outlook Teams event"
date: 2026-12-11
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/docs/mobile-ui-patterns.md"
  - "apps/web/src/features/calendar/components/EventReplacementDialog.tsx"
  - "apps/web/src/features/calendar/components/call/CallEditor.tsx"
  - "apps/web/src/features/calendar/components/composer/EventDateField.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/EventGuestPolicyRow.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/components/composer/MobileEventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/RecurrenceBuilder.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-parts.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-state.ts"
  - "apps/web/src/features/calendar/components/composer/out-of-office.ts"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerNotices.tsx"
  - "apps/web/src/features/calendar/utils/event-reminders.ts"
  - "apps/web/src/features/calendar/utils/recurrence.test.ts"
  - "apps/web/src/features/calendar/utils/recurrence.ts"
  - "apps/web/tests/functional/outlook-teams-focus.spec.ts"
  - "apps/web/tests/functional/outlook-teams-focus/fixture.tsx"
  - "apps/web/tests/functional/outlook-teams-focus/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): keep keyboard focus after Undo or Replace on an Outlook Teams event

[#877](https://github.com/macro-inc/macro-internal/pull/877).

## Symptom

On an Outlook event with Teams, pressing Undo on the can't-remove-Teams notice
left keyboard focus on the page, and in the Replace Outlook event dialog,
pressing Replace event (or another step's button) dropped focus to the page, or
on a phone to the sheet, so the next Tab started over instead of reaching Done.

## Root cause

Both buttons remove or disable themselves: Undo ends the state that renders its
notice, and each replacement step disables its button while it runs and then
swaps the view. A focused element that unmounts or becomes disabled loses focus
to the document, and neither handler named a successor. Kobalte's dialog focus
scope does not refocus inside the dialog when that happens, and the phone
sheet's focus trap only refocuses the sheet itself.

## Fix

Undo focuses the composer's call row it restored, found by a marker within the
composer's form. While a replacement step runs, focus that left its disabled
button is held on the dialog's panel, a group named by the dialog's title;
once the step settles (or fails), it returns to the
button that ran the step or the step's next action (the acknowledgement,
Continue replacement, Done, Review replacement), with Close as the last
fallback.

## How it was found

The dev check of the Outlook Teams replacement fix, walking the flow with the
keyboard.

## Prevention

`apps/web/tests/functional/outlook-teams-focus.spec.ts` drives the real
composer and dialog on desktop and phone and asserts where focus lands after
Undo, Replace event, Check progress and Review replacement, and samples every
frame while each of those steps runs to check focus never leaves the dialog;
it fails without the fix.

## Prior art

- [#666](https://github.com/macro-inc/macro-internal/pull/666): a notice holding
  the focused button unmounted and dropped focus to the body; the handler must
  move focus to a surviving control.
- [#581](https://github.com/macro-inc/macro-internal/pull/581): a focused
  button that unmounts with its row needs the sibling control focused after the
  committed action.
- [#605](https://github.com/macro-inc/macro-internal/pull/605): in the calendar
  composer, a captured return target fails once it unmounts; resolve a
  connected, enabled one lazily.
- [#542](https://github.com/macro-inc/macro-internal/pull/542): a dialog step
  whose opener is gone must focus the first target still connected and enabled.
- [#616](https://github.com/macro-inc/macro-internal/pull/616): a view that
  swaps content hands focus to its replacement's primary control.

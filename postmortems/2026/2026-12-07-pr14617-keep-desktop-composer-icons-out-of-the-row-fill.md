---
pr: 14617
title: "fix(calendar): keep desktop composer icons out of the row fill"
date: 2026-12-07
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/call/CalendarCallPresentation.tsx"
  - "apps/web/src/features/calendar/components/call/CallEditor.tsx"
  - "apps/web/src/features/calendar/components/composer/EventComposer.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerBusy.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerReminderSelect.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopComposerFields.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerCalendar.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerDecline.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerDeclineMessage.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerDescriptionEditor.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerMenu.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerVisibility.tsx"
  - "apps/web/src/features/calendar/components/composer/rows/ComposerGuestsGroup.tsx"
  - "apps/web/src/features/calendar/components/composer/rows/ComposerRow.tsx"
  - "apps/web/src/features/calendar/components/composer/rows/ComposerSummary.tsx"
  - "apps/web/src/features/calendar/components/composer/rows/ComposerTextRow.tsx"
  - "apps/web/src/features/calendar/components/composer/rows/PhoneGuestsGroup.tsx"
  - "apps/web/src/features/calendar/core/composer-guests.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "apps/web/src/features/calendar/views/composer/CalendarComposerDebug.tsx"
  - "postmortems/2026/2026-12-07-pr14617-keep-desktop-composer-icons-out-of-the-row-fill.md"
severity: user-facing
source: written
---

# fix(calendar): keep desktop composer icons out of the row fill

[#14617](https://github.com/macro-inc/macro/pull/14617), merged 2026-12-07.

## Symptom

In the desktop event composer, hovering any row filled the whole row, icon
included, and the calendar, reminder, busy and visibility menus showed a
full-width field at rest. On a meeting someone else organizes, opening
Guests on a copy with only the organizer and the viewer showed only "Only
the organizer can invite guests." in place of the people.

## Root cause

Each desktop row's control drew the row's icon inside itself
(`useComposerRowIcon`, `-ml-3 w-[calc(100%+--spacing(3))]`) so its hover
spanned the icon, a phone pattern applied to every desktop row. Separately,
`eventGuestEmails` leaves the viewer out of a guest's chosen guests, and the
guest rows render only when someone besides the organizer is chosen, so the
viewer-and-organizer case rendered no list and only the restriction text.

## Fix

`ComposerRow` keeps the icon in its own column and the value's control, fill and
hover in the value column; a two-line control reports itself so the icon stays on
its first line, and resets when it unmounts. The four calendar settings use a row
trigger across the value column with no fill at rest. The composer lists and counts
`shownComposerGuests` (the chosen guests plus the viewer's own row) without changing
what a save sends, under one short note.

## How it was found

Review of the desktop composer against its layout spec.

## Prevention

Browser tests in `composer.browser.e2e.ts` for a guest's copy with one and
two guests on desktop and phone, for a row's icon staying on the first
line after its summary opens, and for the calendar settings spanning their
value column with no fill until hovered; unit tests for `shownComposerGuests`.

## Prior art

- 53421afae06 drew each composer row's icon inside its control, the change
  this reverses on desktop.
- 06964e1c9e4 limited composer hover and focus styling to field triggers;
  the second time hover has widened past the value.
- [#8643](https://github.com/macro-inc/macro/pull/8643): a guest copy holding
  only the viewer was read as a restriction; treat a partial list as a list.
- [#8633](https://github.com/macro-inc/macro/pull/8633) and
  [#8664](https://github.com/macro-inc/macro/pull/8664): guest actions gated
  on "others" in the list; the listed viewer doesn't change those gates.
- [#8557](https://github.com/macro-inc/macro/pull/8557) and
  [#8654](https://github.com/macro-inc/macro/pull/8654): a guest without
  modify rights gets a locked composer that should still show its guests.
- [#5891](https://github.com/macro-inc/macro/pull/5891): organizer and viewer
  rows are matched by address case-insensitively; keep it to avoid doubles.

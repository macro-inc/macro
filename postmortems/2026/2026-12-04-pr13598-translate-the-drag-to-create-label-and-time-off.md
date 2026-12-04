---
pr: 13598
title: "fix(calendar): translate the drag-to-create label and the team out of office section"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/new-event-preview.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/team-ooo.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/TeamOooMemberPicker.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
severity: user-facing
source: written
---

# fix(calendar): translate the drag-to-create label and the team out of office section

[#13598](https://github.com/macro-inc/macro/pull/13598), merged YYYY-MM-DD.

## Symptom

With a non-English interface language, the block drawn while dragging out a
new event on the calendar grid still said "New event", and the calendar
sidebar's Team out of office section stayed English: its name, Configure,
the team picker with its Select all and Reset, the list's dates ("Jan 4 – Jan 5"), its "+N more" and
"Show less", and its empty and failed states.

## Root cause

Both were literals in the JSX. The drag preview in `CalendarGrid.tsx` has
rendered "New event" since the selection preview was built, and the toggle
in `TeamOooUpcomingList` was added with its English text when the list
learned to expand. The messages that say the same thing already existed
(`calendar.newEvent`, `calendar.moreEvents`, `common.showLess`), but
`calendar.newEvent` and `common.showLess` had never been translated, so even
the places that used them were English in every language.

Inside the Team out of office section every label was a literal too, and
the list's dates went through date-fns `format` without a locale.

## Fix

The preview renders `t('calendar.newEvent')` and the toggle renders
`t('calendar.moreEvents', { count })` and `t('common.showLess')`, as the
sidebar's Tasks list does. `calendar.newEvent`, `common.showLess` and its
pair `common.showMore` are translated into all 20 languages, so controls
that pair Show more with Show less never switch language when pressed. The
rest of the Team out of office section goes through new `calendar.*`
messages translated into all 20 languages, and the list's dates through
`Intl.DateTimeFormat(formatLocale())`, ranges with `formatRange` as the
Agenda's day headers do.

## How it was found

Reviewing the month view's "+N more" fix (#13516) for other hard-coded
calendar text.

## Prevention

`new-event-preview.browser.e2e.ts` drags out an event in English, German and
Japanese and checks the preview's label, and `team-ooo.browser.e2e.ts` reads
a twelve-row time-off list's dates and opens and closes it by mouse and
keyboard, and reads its empty and failed states, in the same three
languages; both fail on the code before this fix. The drag preview
predates interface languages (#8288). The toggle came three days after them,
into a list whose other text was English, where the i18n rule says to match
the surface, so the section's other literals stayed English with it.

## Prior art

- #13516 translated the month's "+N more" link, the same class of bug one
  component over: FullCalendar's own English defaults left out of `t`.
- #9194 added the time-off list's expand control with the English text this
  fixes.
- #10823 translated the database answer card, another surface left with
  literals after the app gained interface languages.

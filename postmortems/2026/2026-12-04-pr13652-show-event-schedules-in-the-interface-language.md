---
pr: 13652
title: "fix(calendar): show event schedules in the interface language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/i18n.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/PhoneMonthTask.tsx"
  - "apps/web/src/features/calendar-view/components/calendar-search-preview.tsx"
  - "apps/web/src/features/calendar-view/components/month/MonthGrid.tsx"
  - "apps/web/src/features/calendar-view/views/calendar-sessions.tsx"
  - "apps/web/src/features/calendar/browser-test/agenda.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/agenda.html"
  - "apps/web/src/features/calendar/browser-test/agenda.tsx"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/hour-gutter.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/sessions.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/EventReplacementDialog.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaSessionRow.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaTaskRow.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopDateGroup.tsx"
  - "apps/web/src/features/calendar/components/composer/when/DesktopWhen.tsx"
  - "apps/web/src/features/calendar/utils/event-forward-summary.ts"
  - "apps/web/src/features/calendar/utils/event-schedule.test.ts"
  - "apps/web/src/features/calendar/utils/event-schedule.ts"
  - "apps/web/src/features/calendar/views/composer/mobile/PhoneWhen.tsx"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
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
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
severity: user-facing
source: written
---

# fix(calendar): show event schedules in the interface language

[#13652](https://github.com/macro-inc/macro/pull/13652), merged YYYY-MM-DD.

## Symptom

With a non-English interface language, the line that says when an event
happens stayed English: an all-day event in Agenda and in the phone Month
day sheet read "Wed, Dec 9 · All day", and a multi-day one "Dec 9 – Dec 11
· All day", with the weekday and month in the browser's language rather than
the interface language. Agenda's time column beside it said "All day" too,
and the rest of both surfaces' words ("No events", "(Untitled)", "Untitled
task") stayed English under day headings already in the interface
language.

## Root cause

`formatEventSchedule` formatted its dates with module-level
`Intl.DateTimeFormat(undefined, …)` instances, the browser's locale, and
wrote "All day", "No duration", "@" and the range dash as literals. It was
written for the forwarded-invitation email (#8555) five days before
interface languages arrived (#8288), and Agenda rows, the phone Month day
sheet, event details and the Outlook replacement dialog (#11673) all reuse
it. `calendar.allDay`, which Agenda's time column renders, already went
through `t` but had never been translated, and neither had any other
message of Agenda or the day sheet: only their day headings used
`formatLocale()`.

## Fix

The line is built from four `calendar.schedule*` messages, so each language
chooses its own joiner and range mark, and its dates are formatted with
`formatLocale()`. English reads exactly as before. The messages and
`calendar.allDay` are translated into all 20 languages, and so are the rest
of Agenda's and the day sheet's own messages, so both surfaces are translated
whole, as is the phone Month grid, whose only other messages are its
untitled-item labels and its name. Their untitled-task label is a new
`calendar.agendaUntitledTask`:
`calendar.untitledTask` also renders on the Tasks sidebar, the grid's task
chips, the composer's Task tab and session details, none of them translated
yet.

`formatEventScheduleInEnglish` runs the same builder under `inEnglish` with
the browser's locale: event details, planned-session details and the Outlook
replacement dialog, not translated yet, keep one language until they are
translated whole, and the forwarded-invitation email stays in English like
the rest of its body.

Translating `calendar.allDay` exposed one more thing: Week and Day hand it to
FullCalendar as the all-day row's label, which the app hides but FullCalendar
measures when it sizes the hour gutter. Translated, it widened the gutter
from 40px to 56px in German and to 60px in French, Italian and Finnish. The
hidden label now takes no width (`calendar.css`), so the hour labels alone
size the gutter.

The event composer's All day toggle read `calendar.allDay` as well, and the
composer isn't translated yet, so it would have read "Ganztägig" among its
English fields. The toggle reads its own untranslated
`calendar.composerAllDay`, to be translated with the rest of the composer's
messages, and calendar Search, also untranslated, reads its own
`calendar.searchAllDay`.

## How it was found

A dev check of another calendar fix in a non-English interface language,
where the event schedule line read in English.

## Prevention

`event-schedule.test.ts` formats every shape of the line (timed, overnight,
zero-length, one all-day day, several) in German and Japanese and fails on
the code before this fix; it also pins English and the English variant.
`agenda.browser.e2e.ts` renders Agenda's real header and rows, the phone
Month grid and its day sheet in English, German and Japanese and checks each
reads in one language; it fails without the new translations.
`composer.browser.e2e.ts` opens a new event's composer in German and
Japanese and checks its All day toggle is in the same language as its other
labels. Before translating a message, list every surface that renders it
(`rg "'<namespace>.<key>'" src`): a message shared with a surface that isn't
translated yet needs that surface's own key.
`hour-gutter.browser.e2e.ts` checks in English, German and French that the
hour gutter is as wide as its hour labels, and fails without the CSS change.
The schedule line predates interface languages, and its translated callers
render it only for all-day events, so nothing on screen in English hinted at
it.

## Prior art

- #13598 translated the drag-to-create label and the Team out of office
  section, moving their dates from date-fns without a locale to
  `formatLocale()`: the same class of bug in sibling calendar surfaces.
- #13516 translated the month's "+N more" link, FullCalendar's English
  defaults left out of `t`.
- #11673 made the Outlook replacement dialog show its time through
  `formatEventSchedule`, so that dialog inherited the English line.
- #8555 brought in the forwarded-invitation email, whose body uses the line,
  before interface languages existed.

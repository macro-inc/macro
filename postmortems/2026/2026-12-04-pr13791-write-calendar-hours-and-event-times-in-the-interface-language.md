---
pr: 13791
title: "fix(calendar): write the calendar's clock in the interface language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/date-time-range/clock-format.test.ts"
  - "apps/web/src/components/date-time-range/clock-format.ts"
  - "apps/web/src/features/calendar-view/browser-test/axis.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-grid-axis.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/availability/availability.ts"
  - "apps/web/src/features/calendar/browser-test/agenda.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/clock.browser.e2e.ts"
  - "apps/web/src/features/calendar/core/when-summary.ts"
  - "apps/web/src/features/calendar/utils/event-schedule.test.ts"
  - "apps/web/src/features/calendar/utils/event-schedule.ts"
  - "apps/web/src/features/calendar/utils/time-format.ts"
  - "apps/web/src/features/property/utils/formatting.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
  - "postmortems/2026/2026-12-04-pr13791-write-calendar-hours-and-event-times-in-the-interface-language.md"
severity: user-facing
source: written
---

# fix(calendar): write the calendar's clock in the interface language

[#13791](https://github.com/macro-inc/macro/pull/13791), merged YYYY-MM-DD.

## Symptom

With the calendar's 12-hour clock and a non-English interface language, the
grid's hour labels, event times, the current time, Agenda and the phone
Month day sheet read `8am` and `3:15pm` beside dates and words in the
interface language (Japanese, Korean, Spanish and every other language with
a day period of its own).

## Root cause

`components/date-time-range/clock-format.ts` built its `Intl.DateTimeFormat`
instances once at module load with an `undefined` (browser) locale, and the
calendar's helpers in `features/calendar/utils/time-format.ts` never passed
`formatLocale()`, while the calendar's dates beside them did. With an English
browser every clock came out English. The compact form also lowercased the
day period and dropped the space before it for every language, and hid
`:00` on the hour by dropping parts, which left `午後3` without its `時`
in a Japanese browser.

## Fix

The clock formatter takes a locale and caches formatters per locale. Only a
plain AM/PM is lowercased and closed up. A time on the hour in another
language is written as the language writes an hour (`午前8時`, `3 p. m.`).
A range names a day period both ends share once, where the language puts
it. The calendar's time helpers pass `formatLocale()`. Callers on surfaces
not translated yet, or whose text is sent elsewhere, keep the browser's
clock: the schedule line's English variant, copied availability, task
properties, and the composer's When summary, which keeps the clock of the
time fields beside it until both move together. Command K's event draft, translated alongside,
reads the calendar's helper and so writes the interface language's clock.

Korean's 12-hour hour labels (`오전 10시`) then broke over two lines in the
phone grid's fixed 46px gutter. The gutter now keeps them on one line and
widens, with the days beside it, when its widest label needs more room.

## How it was found

_not recorded_

## Prevention

`clock-format.test.ts` pins clocks and ranges in ten locales, passing each
locale explicitly so the machine's own does not decide.
`event-schedule.test.ts` checks the 12-hour schedule line in German and
Japanese. `clock.browser.e2e.ts` reads the real week's hour label, an
event's time and the current time in English, German, Japanese and Korean.
`agenda.browser.e2e.ts` reads Agenda's and the day sheet's times.
`axis.browser.e2e.ts` checks that the phone gutter holds every label on one
line, with the days starting at its edge. The calendar's AGENTS.md says
which helper a translated surface uses for a clock.

## Prior art

- [#13652](https://github.com/macro-inc/macro/pull/13652) fixed the same
  cause in the event schedule line: dates formatted by module-level
  `Intl.DateTimeFormat(undefined, …)` instead of `formatLocale()`.
- [#13770](https://github.com/macro-inc/macro/pull/13770) did the same for a
  mentioned event's hover card, keeping an English variant for surfaces not
  translated yet.
- [#11701](https://github.com/macro-inc/macro/pull/11701) threaded the
  calendar's 12/24-hour choice through the shared `date-time-range`
  controls, the module changed here.
- [#11725](https://github.com/macro-inc/macro/pull/11725) and
  [#11727](https://github.com/macro-inc/macro/pull/11727) fixed surfaces
  that used the locale's clock instead of the calendar's choice: the other
  half of a calendar clock, which this change keeps.

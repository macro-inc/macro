---
pr: 13709
title: "fix(calendar): describe repeats in the reader's language and time zone"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/team-ooo.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/RecurrenceBuilder.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/primitives/create-custom-recurrence.ts"
  - "apps/web/src/features/calendar/utils/event-forward-summary.test.ts"
  - "apps/web/src/features/calendar/utils/event-forward-summary.ts"
  - "apps/web/src/features/calendar/utils/recurrence.test.ts"
  - "apps/web/src/features/calendar/utils/recurrence.ts"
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
  - "postmortems/2026/2026-12-04-pr13709-describe-repeats-in-the-reader-s-language-and-time-zone.md"
severity: user-facing
source: written
---

# fix(calendar): describe repeats in the reader's language and time zone

[#13709](https://github.com/macro-inc/macro/pull/13709), merged YYYY-MM-DD.

## Symptom

The calendar sidebar's team time-off list, translated by #13598, said how a
series repeats in English in every interface language ("Weekly on
Wednesday" beside German dates).

The same rows could also contradict themselves for a reader in another
time zone than the teammate's: a weekly absence starting Thursdays at 23:00
in New York read "Fri, Dec 11 · Weekly on Thursday" in London, since the
date is the reader's and the rule was the event's.

## Root cause

`formatRecurrenceDescription` in `utils/recurrence.ts` built the description
from English literals, with `formatOrdinal` and English plurals, so no
translation could reach it. #13598 translated the rows around it and left
the description out of scope.

`eventRecurrenceDescription` named the weekday of the occurrence in the
event's zone (#8671), which is right for event details read in that zone but
not beside dates in the reader's, which #13468's series rows show.

## Fix

The description is composed from `calendar.recurrence*` messages, with
weekday and month names, lists and dates from `Intl` in `formatLocale()`,
translated into all 20 interface languages. Weekday positions ("first
Monday") are one message each so they can agree in gender and case; a day of
the month picks its form by the language's ordinal plural category.
Untranslated surfaces (event details, the forwarded invitation, the
composer) use `*InEnglish` variants, as #13652 did for the schedule line.

A timed event's rule is shifted by the calendar days between the reader's
zone and the event's at the occurrence's wall time, checked on every day of
the slot's year, so a shift that changes with daylight saving is not used
(New York and London change clocks on different dates, which moves a 19:30
New York start to the same London day for a few weeks). A rule that no shifted wording says exactly (counted weekdays, month
days past the 28th, month-bound rules without month days) keeps the event's
days and names its zone.

## How it was found

The team time-off list's dev check under #13598 in German and Japanese, and
a reader in another zone than a teammate with a weekly absence.

## Prevention

`team-ooo.browser.e2e.ts` checks a Tokyo teammate's weekly and monthly
series from New York in English, German and Japanese: the weekly one on the
reader's Wednesday, the monthly one naming Tokyo's zone. It fails on the
code before this fix. `recurrence.test.ts` covers the descriptions in
English, German and Japanese, the English variants under a translated
interface, and the zone cases (east and west, counted weekdays, the month's
end, daylight saving in one zone and on other dates in two, an unknown
zone). The calendar `AGENTS.md` records the
reader-zone rule and that `TZDateMini.tz` reads the local day under
Playwright's fixed clock.

## Prior art

- #13652 split `formatEventSchedule` from `formatEventScheduleInEnglish` and
  translated it into every language with de/ja tests; this follows it.
- #13598 translated the team time-off list and left the repeat label in
  English.
- #13468 built the series row's label from `recurrenceLines`, with the row's
  date in the reader's zone, which exposed the zone mismatch.
- #8671 made the description read the weekday in the event's zone.
- #8663 and #13451/#13469 infer or show a weekday from the same zone as the
  date beside it; their west/east tests are the model here.
- #8288 introduced interface languages and `inEnglish()`.

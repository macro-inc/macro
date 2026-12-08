---
pr: 13805
title: "fix(calendar): write the end times' lengths in the interface language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/date-time-range/date-time-range-context.tsx"
  - "apps/web/src/components/date-time-range/end-time.tsx"
  - "apps/web/src/components/date-time-range/time-options.test.ts"
  - "apps/web/src/components/date-time-range/time-options.ts"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/language.ts"
  - "apps/web/src/features/universal-input/browser-test/event-draft.browser.e2e.ts"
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
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

## Symptom

In German, Japanese or any interface language other than English, the end
time list in the calendar's event forms still described each end in English:
`30min`, `1h`, `1h 15min`. The rest of the list and the form around it were
translated. The composer's desktop list and phone time wheel, Command K's
event draft, an agent's event card and a task's due-time picker all showed
it.

## Root cause

`formatDuration` in `components/date-time-range/time-options.ts` built the
length from English unit literals with string templates. The calendar was
translated one surface at a time, and each pass translated the labels these
forms render but not this helper's text: the text never came from `t()`, so
neither the translation update nor the browser suites' English check
(`language.ts`) could see it.

## Fix

`formatDuration` builds the length from three new `calendar` messages
(minutes, hours, and the pattern joining them), translated into all 20
languages with short unit forms. The shared range fields' `EndTime` keeps
lengths English for a host without `labels` (a database's date range cells
and timeline, a date range property, a form's date question), which aren't
translated yet. The English check in `language.ts` reads `{{count}}` as a
number, so the new `{{count}}min` message doesn't flag German words such as
"Termin".

## How it was found

A review of the calendar's event forms in German and Japanese, with the end
time list open.

## Prevention

`time-options.test.ts` checks German and Japanese lengths and English for an
untranslated host; it fails on the old helper. The composer's browser walk
(German and Japanese) and Command K's German draft walk open the end time list
and run the English check on it, which now covers these messages.

## Prior art

- [#13652](https://github.com/macro-inc/macro/pull/13652): event schedules
  hard-coded "All day" and the range dash in a helper; fixed with
  per-language messages that pick their own joiner. Same shape here.
- [#13709](https://github.com/macro-inc/macro/pull/13709): repeat descriptions
  built from English literals and suffixes; fixed with plural messages
  instead of concatenated units.
- [#13753](https://github.com/macro-inc/macro/pull/13753): translated the
  composer and the agent's draft, including the time wheel this length labels,
  and added `english` options for surfaces not yet translated.
- [#13695](https://github.com/macro-inc/macro/pull/13695): translating a
  shared message changed an untranslated surface; this change keeps the
  shared fields' lengths English where their host isn't translated.
- [#13784](https://github.com/macro-inc/macro/pull/13784): text has to come
  from `t()` where it renders, so it follows a language switch.

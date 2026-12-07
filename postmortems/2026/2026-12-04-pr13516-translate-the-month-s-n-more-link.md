---
pr: 13516
title: "fix(calendar): translate the month's \"+N more\" link"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/more-link.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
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

# fix(calendar): translate the month's "+N more" link

[#13516](https://github.com/macro-inc/macro/pull/13516), merged 2026-12-04.

## Symptom

A day in the month view with more meetings than fit showed "+N more" in
English whatever the interface language. Its tooltip ("Show N more events")
and the close button of the list it opens were English too.

## Root cause

Those words are FullCalendar's own defaults (`moreLinkText`, `moreLinkHint`,
`closeHint`). The app registers no FullCalendar locale and `CalendarGrid.tsx`
passed none of these options, so FullCalendar used its built-in English and
the strings never went through `t`. `calendar.moreEvents` also existed only
in English.

## Fix

`CalendarGrid.tsx` passes the three options from `t`: `calendar.moreEvents`,
a new `calendar.showMoreEvents` and `common.close`, with the count formatted
for the interface language, and the two calendar messages are translated
into all 20 languages. The count options are functions FullCalendar calls
while it renders, outside Solid, so they are built in memos that read the
message: they get a new identity when the language's messages load, and the
Solid connector resets the option, which redraws a month drawn before then.

## How it was found

Using the month view with a non-English interface language.

## Prevention

`more-link.browser.e2e.ts` fills a day past its limit in en-US, de-DE,
ja-JP and pl-PL and checks the link's count and words, its tooltip and the
list's close button by mouse and keyboard, plus a German month whose
messages load late; it fails on the code before this fix. The calendar
`AGENTS.md` says FullCalendar's own words go through `t` as options.

## Prior art

None found.

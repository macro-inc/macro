---
pr: 13746
title: "fix(calendar): show the calendar setup banner in the interface language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "apps/web/src/features/calendar-view/components/SyncStatus.tsx"
  - "apps/web/src/features/calendar/browser-test/setup.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/setup.html"
  - "apps/web/src/features/calendar/browser-test/setup.tsx"
  - "apps/web/src/features/calendar/browser-test/stubs/calendar-contexts.ts"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/components/RangeUnavailableBanner.tsx"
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

# fix(calendar): show the calendar setup banner in the interface language

[#13746](https://github.com/macro-inc/macro/pull/13746), merged 2026-12-04.

## Symptom

With a non-English interface language, the banners above the calendar grid
read English over its translated weekday headers, and inline in Agenda, whose
rows were already translated: the setup banner ("Connect your calendar",
"Enable calendar", "Calendar is off", "Reconnect calendar", "Calendar for …
stopped syncing", their descriptions and buttons), the first sync's "Syncing
your calendar…", and "Calendar events aren’t available for this date range."

## Root cause

`SetupStatus.tsx` kept its copy in a `SETUP_MESSAGES` table of English
literals, and `SyncStatus` and `RangeUnavailableBanner` wrote theirs inline.
All three predate the app's interface languages; #11565 moved setup into the
banner above the grid. The grid (#13516, #13598) and Agenda (#13652) were
translated around them, and nothing checked the banners in another language.

## Fix

Every title, description and button reads its own message, translated into all
20 interface languages, with the stopped calendar's address as a placeholder.
The banners don't reuse `calendar.connectCalendar`, `connectYourCalendar` or
`syncingCalendar`: the booking link prompts and the composer render those and
aren't translated yet.

## How it was found

A German walk of the calendar after the grid and Agenda were translated.

## Prevention

`setup.browser.e2e.ts` mounts the real banners over the inbox and calendar
queries and reads each state in German and Japanese, plus a banner drawn
before the German messages arrive; it fails on the code before this fix. When
translating a view, list what renders inside it, banners and empty states
included, not only its main component.

## Prior art

- #13729 translated the phone calendar menu whole and gave messages shared
  with untranslated surfaces their own keys, as this change does.
- #13652 translated Agenda's rows and the phone Month, leaving the inline
  `AgendaSetup` banners as the English part of Agenda.
- #13598 and #13516 translated the grid's labels and the month's "+N more",
  the translated text the banners sit above; #13516's late-load test is the
  model for this one's.
- #11565 moved setup from an overlay to the banner above the grid, which put
  its English directly over the translated weekday headers.

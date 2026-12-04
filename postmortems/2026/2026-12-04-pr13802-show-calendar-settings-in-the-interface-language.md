---
pr: 13802
title: "fix(calendar): show Calendar settings in the interface language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/date-time-range/TimeWheel.tsx"
  - "apps/web/src/features/calendar-team/calendar-team.tsx"
  - "apps/web/src/features/calendar-team/components/team-sharing-settings.tsx"
  - "apps/web/src/features/calendar-time-zone/calendar-time-zone.tsx"
  - "apps/web/src/features/calendar-time-zone/time-zone-settings.tsx"
  - "apps/web/src/features/calendar-time-zone/views/mobile/time-zone-settings.tsx"
  - "apps/web/src/features/calendar-time-zone/views/time-zone-settings.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/prompts-language.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/prompts.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/busy-calendars.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-parts.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-time-zone-settings.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/availability/time-controls.tsx"
  - "apps/web/src/features/calendar/browser-test/colors.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/settings-language.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/settings.html"
  - "apps/web/src/features/calendar/browser-test/settings.tsx"
  - "apps/web/src/features/calendar/browser-test/stubs/view-shell.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/calendar-settings.tsx"
  - "apps/web/src/features/calendar/components/calendar-color-picker.tsx"
  - "apps/web/src/features/calendar/components/connected-calendars.tsx"
  - "apps/web/src/features/calendar/components/next-meeting-countdown-setting.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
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
  - "apps/web/tests/calendar-team/browser.ts"
  - "postmortems/2026/2026-12-04-pr13802-show-calendar-settings-in-the-interface-language.md"
severity: user-facing
source: written
---

# fix(calendar): show Calendar settings in the interface language

[#13802](https://github.com/macro-inc/macro/pull/13802), opened 2026-12-04.
## Symptom

With the interface in another language, Settings → Calendar and the phone
Calendar settings page read mostly in English: section titles, account rows,
the Busy switches, the long note under the calendar list, team sharing, the
countdown setting and their loading and failure states. On a phone the Busy
calendars page was English too. Parts the calendar page already showed
translated, the color picker, the turn-off confirmation, a failed time zone
save and the phone time wheel, were forced back to English on these pages so
the page stayed in one language.

## Root cause

The calendar was translated one surface at a time, and Settings was never one
of them. Its desktop components wrote their text as English literals
(`connected-calendars.tsx`, `calendar-settings.tsx`,
`next-meeting-countdown-setting.tsx`, `team-sharing-settings.tsx`), and the
phone page's `calendar.*` messages had English only. Each earlier pass that
translated a part Settings also renders pinned it to English there instead:
`CalendarColorPicker`'s `english`, `useCalendarTimeZone({ english: true })`,
`TurnOffCalendarDialog`'s `english` on both settings pages and
`AvailabilityPhoneTime`'s `english` on the phone page.

## Fix

Every string on the three pages goes through `t`, with the new messages and
the phone page's untranslated ones translated into all 20 languages. The
English pins come off: the color picker's `english` mode,
`useCalendarTimeZone`'s `english` option and the time wheel's are removed (no
caller needs them any more), and only Settings → Email still asks the turn-off
confirmation for English. The retry buttons use `calendar.retry` here instead
of `common.retry`, which nine untranslated surfaces share. Longer
translations fit: the desktop sharing select sizes to its value, and a phone
settings select row moves its value under its label instead of cutting the
label.

## How it was found

A dev walk of the calendar settings with the interface in another language.

## Prevention

`settings-language.browser.e2e.ts` mounts the real `CalendarSettings` and
`MobileCalendarSettingsPage` signed in, over the calendar, inbox,
availability, time zone and team sharing routes, and fails in German and
Japanese on any calendar or common message still shown in English: on the
page, its color picker, its turn-off confirmation, the phone page's
availability wheel and its Busy calendars page, and on a cut phone sharing row (German's was cut by a few
pixels). `colors.browser.e2e.ts` now expects the picker Settings →
Calendar opens in German, and the prompts suite's English turn-off case is
Settings → Email's.

## Prior art

- #13771: translated the calendar header, sidebar and prompts and pinned the
  turn-off confirmation and time zone failure to English on Settings; this
  removes those pins for the calendar pages.
- #13784: translated Copy availability and pinned the phone settings page's
  availability wheel to English until this change; the pin and the wheel's
  option go here.
- #13729: a key translated for the phone menu leaked into an untranslated
  section; shared messages got their own keys, the rule this change follows
  for Copy availability and retry.
- #13746: a table of English literals outlived the translation of the views
  around it; list everything rendered inside a translated view.
- #13734 and #13753: earlier passes that left neighbouring surfaces pinned
  to English variants and added the German and Japanese browser checks
  (`language.ts`) this test reuses.

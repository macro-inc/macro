---
pr: 13729
title: "fix(calendar): show the phone calendar menu in one language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/TeamOooMemberPicker.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/booking-links-section.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/calendar/availability/CopyAvailabilityButton.tsx"
  - "apps/web/src/features/calendar/browser-test/colors.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/phone-menu.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/tasks-list.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/tasks-list.tsx"
  - "apps/web/src/features/calendar/browser-test/team-ooo-picker.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "apps/web/src/features/calendar/components/calendar-color-picker.tsx"
  - "apps/web/src/features/calendar/components/connected-calendars.tsx"
  - "apps/web/src/features/calendar/components/tasks/TaskSidebarList.tsx"
  - "apps/web/src/features/calendar/components/tasks/TaskSidebarRow.tsx"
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

# fix(calendar): show the phone calendar menu in one language

[#13729](https://github.com/macro-inc/macro/pull/13729), merged YYYY-MM-DD.

## Symptom

With a non-English interface language, the phone calendar menu read English
"Team" and "Out of office" above a translated "Configure". Everything else in
the menu was English as well: its title, the view names, Tasks, Calendars,
Booking links, Settings, a calendar's options page, and the Done button of the
Configure sheet beside a translated Cancel.

## Root cause

The phone menu (`MobileCalendarSidebar`) was built with English literals and
messages that existed only in English. #13598 translated the desktop sidebar's
Team out of office section, including `calendar.configureTeam` and
`configureTeamCalendars`. Half an hour later #13622 added the phone menu's
Configure row on those same messages, inside a section whose other labels were
English, so that one row read in the interface language. Its sheet, the shared
`PickerSheet`, had a translated `mobile.cancel` but an English-only
`mobile.done`.

## Fix

The phone menu is translated whole into all 20 interface languages, with what
it opens: a calendar's color picker and the Configure sheet's Done and empty
search. A message the menu shares with a surface that isn't translated yet
gets a menu key of its own (`calendar.menu*`, `calendar.taskList*`,
`settingsSubscriptionCalendar`), so that surface stays English throughout: the
header's view names, the composer, the desktop Booking links, `common.back`
and Settings → Calendar. The color picker is a component both the menu and
Settings → Calendar open, so it takes `english`, which Settings passes. The
title reads `nav.calendar` instead of the composer's `composerCalendar`.

## How it was found

Filed as a task after #13622 added the phone Configure row.

## Prevention

`phone-menu.browser.e2e.ts` mounts the real `MobileCalendarSidebar` on a touch
phone in German and Japanese. It reads every section, a calendar's options
page and color picker, and the Configure sheet, and fails on the code before
this fix; `tasks-list.browser.e2e.ts` reads the Tasks list's rows, empty state
and failed load in the same languages. Before translating a message, list
every surface that renders it (`rg "'<ns>.<key>'" src`), as the i18n rule
says, and when reusing one in a new place, check that the place speaks the
same language: #13622 reused a message that had become translated while it was
in review.

## Prior art

- #13598 translated the desktop sidebar's Team out of office section,
  including the Configure messages this menu shares. Its e2e covers only the
  desktop sidebar.
- #13652 hit the same class of bug: translating `calendar.allDay` reached the
  untranslated composer and Search, which then got their own keys. Its
  Prevention asks for the surface listing used here.
- #13516 translated the month's "+N more" link, another calendar surface whose
  message existed but was English-only.

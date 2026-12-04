---
pr: 13771
title: "fix(calendar): show the calendar header, sidebar and prompts in the interface language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/i18n.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/PickerSheet.tsx"
  - "apps/web/src/components/view-shell/NavigationSheet.tsx"
  - "apps/web/src/components/view-shell/ViewNavigationControls.tsx"
  - "apps/web/src/components/view-shell/browser-test/touch-sidebar-language.browser.e2e.ts"
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/calendar-time-zone/calendar-time-zone.tsx"
  - "apps/web/src/features/calendar-time-zone/time-zone-settings.tsx"
  - "apps/web/src/features/calendar-time-zone/views/time-zone-prompt.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/fixture-state.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/fixture.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/language.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/phone-language.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/prompts-language.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/prompts.html"
  - "apps/web/src/features/calendar-view/browser-test/header/prompts.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/sidebar-language.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/sidebar.html"
  - "apps/web/src/features/calendar-view/browser-test/header/sidebar.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-time-zone.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-view-context.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/posthog.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/user-context.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/view-shell.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/vite.config.ts"
  - "apps/web/src/features/calendar-view/calendar-call-sidebar.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarCreateMenu.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarPeopleFilterSubmenu.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearchFilters.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar-view/components/calendar-search-preview.tsx"
  - "apps/web/src/features/calendar-view/views/booking-links-section.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-time-zone-settings.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-drawer.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/availability/CopyAvailabilityButton.tsx"
  - "apps/web/src/features/calendar/browser-test/phone-menu.browser.e2e.ts"
  - "apps/web/src/features/calendar/calendar-settings.tsx"
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/MonthDrawer.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "apps/web/src/features/calendar/components/TurnOffCalendarDialog.tsx"
  - "apps/web/src/features/meetings/components/call-sidebar.tsx"
  - "apps/web/src/features/meetings/views/call-sidebar.tsx"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.tsx"
  - "apps/web/src/features/notifications/notifications-blocked-message.ts"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/features/settings/Notifications.tsx"
  - "apps/web/src/features/sidebar-promotion/core/promotions.ts"
  - "apps/web/src/features/video-tutorials/components/TutorialEntries.tsx"
  - "apps/web/src/features/video-tutorials/index.ts"
  - "apps/web/src/features/video-tutorials/views/BlockTutorial.tsx"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar-prompt.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "apps/web/src/lib/i18n/locales/en/nav.ts"
  - "apps/web/src/lib/i18n/locales/en/notifications-inbox.ts"
  - "apps/web/src/lib/i18n/locales/en/view-menus.ts"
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

## Symptom

With a non-English interface language, the calendar page's chrome mixed
languages. On desktop, the header showed English Today, view names, arrows and
Search events beside a translated month. The sidebar's Tasks, Booking links,
Watch tutorial, Connect more calendars and Settings menu were English. On a
phone, Show sidebar, Choose month and the month sheet's Today were English. The
time-zone prompt had an English Not now under a translated question, and the
notifications prompt was English throughout. The phone Configure sheet's German
title ran under Cancel. In Japanese, Configure read 設定, the same word as
Settings, and screen readers announced the month sheet's Today button as
"close".

## Root cause

The calendar was translated one surface at a time: the grid, Agenda, event
details, the phone menu and the banners. The header, the desktop sidebar and
the prompts around them kept their English literals. Some of their messages
existed already, such as `calendar.today` and `chooseMonth`, but were only
partly used. The prompts read `common.notNow`, which no language translates
because the call prompts that share it aren't translated.

The sheet's header grid (`1fr auto 1fr`) gave the title its whole width first.
A title wider than the room between the buttons overlapped them.

corvu's `Drawer.Close` sets `aria-label="close"` by default. That label replaced
the visible text of any close part rendered as a labelled button.

## Fix

The header, the desktop sidebar, the phone header and month sheet, and the
sidebar toggle and sheet are translated whole. So are the time-zone and
notifications prompts and the turn-off confirmation, with their toasts. A
message or part shared with a surface that isn't translated yet gets its own key
(`calendarPrompt.notNow`, `notificationsInbox.prompt*`). Otherwise it takes
`english`, which Settings and the phone settings page pass to
`TurnOffCalendarDialog` and to the time zone setting's failed save. The sheet
header keeps each button's column at least as wide as its button
(`minmax(max-content, 1fr)`), so the title wraps between them. Japanese and
Traditional Chinese Configure now say "choose members". The month sheet's Today
button passes an empty `aria-label`, as `PillTabs` does, so its text names it.

## How it was found

Filed as tasks after the phone menu's translation (#13729) left the header and
sidebar around it in English, and from that PR's walk on dev.

## Prevention

Browser tests read each of these surfaces in German and Japanese, and each
fails on the code before this fix:

- the header, the desktop sidebar, the phone header and its month sheet, and the
  prompts and turn-off confirmation, in the calendar header fixture;
- Show sidebar and its sheet, in the view shell suite;
- the Configure sheet's title placement, in `phone-menu.browser.e2e.ts`.

Each first checks the language has every message it reads. Without that check,
a missing translation falls back to English and the test then expects English.

The i18n rule now names library parts with English defaults, such as corvu's
`Drawer.Close` and FullCalendar's more link, which get their name from `t` or
from their own text.

## Prior art

- #13729 translated the phone calendar menu and gave it `calendar.menu*` keys
  because the header was still English; this finishes the header.
- #13695 and #13746 kept shared keys (`calendar.newEvent`, the banner messages)
  on untranslated surfaces by adding keys of their own, as this does for Not
  now.
- #13516 translated FullCalendar's English defaults, the same class as corvu's
  "close".
- #13598 left a Show more / Show less pair half translated; this translates both
  of every toggle pair (Show and Hide sidebar, Expand and Collapse an account).

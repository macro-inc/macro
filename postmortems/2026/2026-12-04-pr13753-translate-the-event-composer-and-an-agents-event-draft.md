---
pr: 13753
title: "fix(calendar): translate the event composer and an agent's event draft"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/date-time-range/TimeWheel.tsx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/components/calendar-search-preview.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/availability/time-controls.tsx"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/draft.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/language.ts"
  - "apps/web/src/features/calendar/components/CalendarGridSkeleton.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerAdditionalFields.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerBusy.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerOptionsToggle.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerReminderSelect.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopComposerFields.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopDateGroup.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/components/composer/out-of-office.ts"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerDropTarget.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerReminderPill.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerReminders.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerTimeZone.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerTitle.tsx"
  - "apps/web/src/features/calendar/components/composer/phone-menu/PhoneMenuPage.tsx"
  - "apps/web/src/features/calendar/components/composer/recurrence/RecurrenceEnds.tsx"
  - "apps/web/src/features/calendar/components/composer/recurrence/RecurrenceFrequency.tsx"
  - "apps/web/src/features/calendar/components/composer/recurrence/RecurrenceWeekdays.tsx"
  - "apps/web/src/features/calendar/components/composer/task-tab/ComposerTaskResults.tsx"
  - "apps/web/src/features/calendar/components/composer/when/DesktopWhen.tsx"
  - "apps/web/src/features/calendar/components/composer/when/WhenDate.tsx"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-conference.ts"
  - "apps/web/src/features/calendar/primitives/create-custom-recurrence.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "apps/web/src/features/calendar/utils/event-reminders.ts"
  - "apps/web/src/features/calendar/utils/recurrence.test.ts"
  - "apps/web/src/features/calendar/utils/recurrence.ts"
  - "apps/web/src/features/calendar/views/composer/StandaloneComposerActions.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerCompactTitle.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerPeoplePage.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerRecurrence.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerReminders.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerTimeZone.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/PhoneWhen.tsx"
  - "apps/web/src/features/universal-input/views/calendar-draft.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/EventPreview.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/event-preview-model.ts"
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
  - "postmortems/2026/2026-12-04-pr13753-translate-the-event-composer-and-an-agents-event-draft.md"
severity: user-facing
source: written
---

# fix(calendar): translate the event composer and an agent's event draft

[#13753](https://github.com/macro-inc/macro/pull/13753), merged YYYY-MM-DD.

## Symptom

In every interface language but English, the event composer (desktop and
phone, the custom repeat dialog, the time wheel) and an agent's event draft
showed English labels, choices and dates ("Does not repeat", "Add
description", "Guests can", "Out of office", "Wed, Jan 2") beside the
calendar and event details around them, which speak the interface language.

## Root cause

The composer predates the interface languages (#8288) and rendered English
string literals, labels built at module load, English plurals and dates
formatted without a locale. As the calendar views around it were translated
(#13516, #13598, #13652, #13709, #13734), each kept the composer out of
scope and gave the parts it shares with them an English variant or an
`english` option, so the composer at least never mixed languages within
itself. Its repeat presets used their own English templates rather than
the repeat wording event details use.

## Fix

Every label, placeholder, accessible name, notice, validation message and
toast in the composer, its custom repeat dialog and time wheel, its discard
prompt, the agent draft card and its calendar preview renders with `t()` from `calendar.*`
messages, translated into all 20 interface languages, with dates and times
in `formatLocale()`. Repeat presets are worded by
`formatRecurrenceDescription`, as event details word a series. Labels built
in module constants became functions read where they render, and the
panel's name follows the language as it loads.

The English options the composer set on shared parts are gone. Surfaces that
are still English and share parts with the composer (the universal input's
event draft, Settings → Calendar's availability times, the email invitation
card) keep their `english` option.

## How it was found

Dev checks of the translated calendar in German and Japanese.

## Prevention

`calendar/browser-test/language.ts` lists every calendar and common message
the language words differently and fails while a surface shows one in
English. `composer.browser.e2e.ts` walks the composer in German and Japanese
on desktop (its folded groups, the repeat menu, the custom repeat dialog and
out of office) and on a phone (its repeat pages and time wheel), and
`draft.browser.e2e.ts` checks an agent's draft; each fails on the code before
this fix. The web and calendar `AGENTS.md` record which calendar surfaces
are translated and which keep `english`.

## Prior art

- #13734 translated event details and gave the parts they share with the
  composer the `english` option this removes.
- #13709 built `formatRecurrenceDescription` from translated messages; the
  repeat presets now use it.
- #13695 kept the composer's new-event name in English through its own
  message; the composer now names it as the grid does.
- #13652 kept the composer's All day toggle in English beside translated
  schedules.
- #13598 translated paired controls together and moved dates off
  locale-less formatting.
- #13516 showed a message translated for one surface and reused by
  another.
- #8288 introduced interface languages and `inEnglish()`.

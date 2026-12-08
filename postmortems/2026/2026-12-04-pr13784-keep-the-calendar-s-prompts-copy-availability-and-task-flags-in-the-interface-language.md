---
pr: 13784
title: "fix(calendar): keep the calendar's prompts, Copy availability and task flags in the interface language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/i18n.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/calendar-time-zone/views/time-zone-prompt.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/prompts-language.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/prompts.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/user-context.ts"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/availability/CopyAvailabilityDialog.tsx"
  - "apps/web/src/features/calendar/availability/availability.ts"
  - "apps/web/src/features/calendar/availability/time-controls.tsx"
  - "apps/web/src/features/calendar/browser-test/copy-availability.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/copy-availability.html"
  - "apps/web/src/features/calendar/browser-test/copy-availability.tsx"
  - "apps/web/src/features/calendar/browser-test/grid.browser.e2e.ts"
  - "apps/web/src/features/calendar/views/availability-time-settings.tsx"
  - "apps/web/src/features/calendar/views/mobile/availability-time-settings.tsx"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.tsx"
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

## Symptom

With a non-English interface language, the notifications prompt and the
calendar's time-zone and Enable calendar prompts could show an English title
and buttons above a translated message (or Japanese ones above German, after
a switch). Copy availability (its dialog, ranges, time pills and
wheels, and its toasts) was English throughout. The flag on a week's `+N more`
that hides due or overdue tasks was named in English, and so was the phone
search page's title.

## Root cause

The prompts built their toast with `t(...)` values, and `showToast` keeps that
config as it was when the prompt opened. The app's first render waits only a
second for the interface language's messages, and the account's language can
switch after that. A prompt that opened in either window kept English until it
closed.

Copy availability was never part of the calendar's surface-by-surface
translation. Its range labels sat in a module constant, so even a `t` call
there would have read the language once, at load.

The task flags and the search page's title already called `t`, but no language
had those messages, so they fell back to English.

## Fix

The prompts give their title, `dismissLabel` and action labels as getters that
call `t`, which the toast reads as it renders. Copy availability reads every
word through `t` under its own `calendar.copyAvailability*` keys, and its range
labels are getters. Settings → Calendar isn't translated yet and shares the
availability time pill, so `AvailabilityPhoneTime` takes the `english` option
and Settings passes it. Every new message, and the three that had no
translations, is now in all 20 languages.

## How it was found

The notifications prompt was found on dev after #13771 translated it, and the
rest in the same walk, after the calendar's header and sidebar were
translated. Review of this change found the Enable calendar prompt beside the
time-zone prompt had the same defect.

## Prevention

Browser tests in German and Japanese fail on the code before this fix:

- `prompts-language.browser.e2e.ts` holds the German messages back until each
  of the three prompts has opened, then switches an open one to Japanese;
- `copy-availability.browser.e2e.ts` reads the real dialog on desktop and a
  touch phone, what it shows after copying, and checks the copied text keeps
  its format;
- `grid.browser.e2e.ts` reads the `+N more` task flags' names.

Each first checks the language has every message it reads.

The web i18n rule now says that a translated string must not sit in an object
something keeps after it opens, and names the toast's fields.

## Prior art

- #13771 translated these prompts, but they read their strings once when they
  opened; this makes them follow the language after that.
- #13734 and #13753 turned labels built in module constants into reads at
  render, as Copy availability's range labels now are.
- #13516 and #13598 found keys that existed only in English, as the task flags'
  and the search title's did.
- #13695 and #13746 gave untranslated surfaces their own keys. Copy
  availability's start and end times do the same, so Settings' keys keep their
  English.

---
pr: 13695
title: "fix(calendar): keep the event composer's title in one language"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerTitle.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerCompactTitle.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
severity: user-facing
source: written
---


# fix(calendar): keep the event composer's title in one language

[#13695](https://github.com/macro-inc/macro/pull/13695), merged 2026-12-04.

## Symptom

With German or Japanese as the interface language, a new event's composer
showed its title placeholder as "Neuer Termin" or "新しい予定" above English
fields ("Event", "Out of office", "All day", "Does not repeat", "Create
event"). The phone composer's compact title, the composer popover's
accessible name and the composer split's name changed the same way.

## Root cause

#13598 translated `calendar.newEvent` so the block drawn while dragging out a
new event on the grid reads in the interface language. The composer reads the
same message for its title placeholder (`ComposerTitle`), the phone compact
title (`MobileComposerCompactTitle`), the popover's title
(`CalendarComposerSurface`) and the split's name (`EventComposerSplit`), and
the composer isn't translated yet, so translating the message for the grid
translated one line of the composer.

## Fix

The four composer sites read a new `calendar.composerNewEvent`, left
untranslated until the composer's messages are translated together. The grid's
drag preview and the phone draft chip keep `calendar.newEvent`, translated.

This puts the title back as it was, not the whole composer in one language:
it still shows shared words that are translated (Cancel, Back, Search, the
time zone search) and dates in the interface language, as it did before
#13598. It reads in one language once it is translated whole.

## How it was found

A dev check of #13598 in German and Japanese.

## Prevention

`composer.browser.e2e.ts` draws a new event in German and Japanese, waits for
the grid's block to name it in the interface language, and checks the
composer's title placeholder stays English like its other labels; it fails on
the code before this fix. #13652 added to the i18n rule
(`.agents/rules/web/i18n.md`): list every surface that renders a message
before translating it, and give one that isn't translated yet its own key.

## Prior art

- #13598 translated `calendar.newEvent` for the drag preview without checking
  the other surfaces that render it; its test covered only the preview.
- #13652 kept the composer's All day toggle English the same way
  (`calendar.composerAllDay`) when it translated `calendar.allDay`, and sent
  event details and the Outlook replacement dialog through `inEnglish` when it
  translated the shared schedule line.
- #13516 translated the month's "+N more" link on its own, and #13598 then
  reused its message in the Team out of office section: calendar surfaces
  translated one at a time share messages with neighbours that aren't.
- #8288 introduced interface languages and `inEnglish()` for labels that stay
  English inside a translated surface.

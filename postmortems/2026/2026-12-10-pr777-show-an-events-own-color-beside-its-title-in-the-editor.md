---
pr: 777
title: "fix(calendar): show an event's own color beside its title in the editor"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/desktop/CalendarComposerIdentity.tsx"
  - "apps/web/src/features/calendar/core/composer.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.test.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "apps/web/src/features/calendar/views/composer/create-standalone-composer-setup.ts"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerCompactTitle.tsx"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerTitle.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-10-pr777-show-an-events-own-color-beside-its-title-in-the-editor.md"
severity: user-facing
source: written
---

# fix(calendar): show an event's own color beside its title in the editor

[#777](https://github.com/macro-inc/macro-internal/pull/777).

## Symptom

An event given its own color in Google (a single event, or a whole series)
showed that color on the grid and in its details, but opening Edit event
showed its calendar's color in the square beside the title, so the event
seemed to change color while being edited.

## Root cause

When event colors reached the grid and details, the composer was left out:
its title swatch on desktop and phone read only the selected calendar's color,
and the composer had no way to know the edited event's own color.

## Fix

The standalone composer passes the edited event's resolved color into the
composer model, whose `eventColor` prefers it over the calendar's. The desktop
identity swatch and both phone title rows use it; new events still show the
calendar they are saved to.

## How it was found

A dev check of event colors, editing a colored single event and a colored
series occurrence.

## Prevention

`create-calendar-composer.test.ts` checks the composer's swatch color: a
saved event's own color, its calendar's when it has none, and the chosen
calendar's for a new event.

## Prior art

- [#557](https://github.com/macro-inc/macro-internal/pull/557) brought event
  colors to the grid, Month, Agenda, details, search and meetings, but not the
  composer's swatches.
- [#13209](https://github.com/macro-inc/macro/pull/13209) fixed an earlier
  mismatch between a calendar swatch and the event fill: every surface should
  read the same color decision.

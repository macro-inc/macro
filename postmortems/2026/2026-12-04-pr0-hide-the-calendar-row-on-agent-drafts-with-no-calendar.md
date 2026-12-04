---
pr: 0
title: "fix(calendar): hide the calendar row on agent drafts with no calendar to choose"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/draft.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/draft.html"
  - "apps/web/src/features/calendar/browser-test/draft.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopComposerFields.tsx"
  - "apps/web/src/features/calendar/core/composer.ts"
  - "apps/web/src/features/calendar/primitives/create-agent-composer.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerCalendar.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): hide the calendar row on agent drafts with no calendar to choose

[#0](https://github.com/macro-inc/macro/pull/0), merged 2026-12-04.

## Symptom

On an agent's event draft, a viewer with no calendar they could write to still
saw a Choose calendar row whose menu opened empty, the preview said "Choose
calendar", and an inbox that needed access read "Reconnect it or choose another
calendar." with nothing to choose.

## Root cause

The shared composer fields hid the calendar row only during a first sync
(`calendarFirstSync`). The draft passes the composer only writable calendars in
good standing, so with none the desktop `ComposerCalendar` and the phone
`MobileComposerCalendar` rendered over an empty option list. The draft's notice
always appended "or choose another calendar", and its preview asked for a
calendar whenever none was selected.

## Fix

The composer model gains `showsCalendarChoice`, false during a first sync or when
the host sets `calendarChoiceHidden`. The agent composer sets it while it has no
calendar options, and the desktop and phone calendar rows read it. The draft's
notice and preview ask for a calendar only while the row is shown. The calendar
view's composer is unchanged.

## How it was found

A dev check of the no-calendar notice in #13480.

## Prevention

`draft.browser.e2e.ts` mounts the real draft composer and preview over routed
calendar and inbox reads on desktop and phone: no calendar row and the right
notice with no calendar or an inbox needing access, the row and "or choose
another calendar" when another calendar exists, and the row and its menu once a
calendar arrives. `DraftComposer.test.tsx` covers the notice in each state.

## Prior art

- [#13480](https://github.com/macro-inc/macro/pull/13480): added the no-calendar notice but left the row and its empty menu.
- [#13010](https://github.com/macro-inc/macro/pull/13010): hid the calendar row during a first sync in the calendar's composer; this extends that rule to the draft.
- [#13371](https://github.com/macro-inc/macro/pull/13371): the draft's connect and reconnect actions, kept as they are.
- [#11352](https://github.com/macro-inc/macro/pull/11352): first sync stays its own state, so a syncing viewer is told to wait.

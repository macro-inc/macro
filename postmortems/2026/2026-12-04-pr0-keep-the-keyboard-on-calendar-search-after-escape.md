---
pr: 0
title: "fix(calendar): keep the keyboard on Search after Escape in a narrow calendar"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-mention-preview.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-occurrence-data.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-search.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/layout-utils.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/open-event-composer.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/soup-search.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/vite.config.ts"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
severity: user-facing
source: written
---

# fix(calendar): keep the keyboard on Search after Escape in a narrow calendar

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

In a calendar pane narrow enough that Search is an icon, Escape in the open
Search field closed it but left keyboard focus on the page body, so the next
Tab started from the top of the page instead of at Search.

## Root cause

Escape focused the Search icon, which `CalendarSearch` rendered inside
`<Show when={props.expanded === false}>`. Closing the field changes the
header's content, so about a frame later `createLabelCollapse` measured again,
starting from nothing collapsed: for that step Search showed as a field, the
`Show` unmounted the focused icon, and the next step mounted a new one.

## Fix

The icon stays mounted and is hidden with `display: none` while the field
shows. The measure is synchronous, so the browser's focus fixup sees the icon
shown again and keeps focus on it.

## How it was found

A focus log during a dev check of the header's collapse order (#13407).

## Prevention

The header browser suite now mounts the real `CalendarSearch` with its queries
stubbed, instead of a stand-in, and presses Escape from Search in Week, Day and
Month across pane widths: focus must stay on the icon (or go on from the field)
and Tab and Shift+Tab must continue from it. It fails with the `Show`.

## Prior art

- [#13282](https://github.com/macro-inc/macro/pull/13282): the same re-measure
  remounted the Search icon between press and release; any measure from nothing
  collapsed remounts controls swapped by `Show`.
- [#13407](https://github.com/macro-inc/macro/pull/13407): the collapse order
  whose dev check found this; its header suite holds the new case.
- [#9330](https://github.com/macro-inc/macro/pull/9330): a focused control
  remounted right after it took focus; keep the node, don't recreate it.
- [#13391](https://github.com/macro-inc/macro/pull/13391): unmounting the
  focused button sent focus to the body.

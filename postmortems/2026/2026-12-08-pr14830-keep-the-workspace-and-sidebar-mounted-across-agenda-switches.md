---
pr: 14830
title: "fix(calendar): keep the workspace and sidebar mounted across Agenda switches"
date: 2026-12-08
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/views/CalendarGridNavigation.tsx"
  - "apps/web/src/features/calendar-view/views/CalendarWorkspaceNavigation.test.tsx"
  - "apps/web/src/features/calendar-view/views/CalendarWorkspaceNavigation.tsx"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaNavigation.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): keep the workspace and sidebar mounted across Agenda switches

[#14830](https://github.com/macro-inc/macro/pull/14830).

## Symptom

Switching between Agenda and Day, Week, or Month remounted the whole calendar
workspace and left sidebar: the sidebar Tasks list went blank, showed its
loading skeleton, and refilled, and leaving Agenda briefly showed an empty view
frame (360–720 ms to the first frame on dev vs 90–470 ms between grid views).

## Root cause

In `Workspace.tsx`, `WorkspaceContent` (containing `ViewShell.Root`,
`CalendarSidebar`, `Header`, and `CalendarComposerDock`) was mounted inside both
branches of `<Show when={gridView()}>`: once under `AgendaNavigation` and once
under `CalendarPagerContextProvider` + `CalendarGridNavigation`. Toggling
between Agenda and any grid view tore down and recreated the entire shell,
reloading sidebar state and forcing `ViewShell.Root` and `SnapPager.Viewport` to
remeasure from scratch.

## Fix

`CalendarWorkspaceNavigation` keeps one `CalendarNavigationProvider` mounted
above `WorkspaceContent` and swaps only the active navigation controller
(Agenda vs grid pager) when `periodView === 'agenda'` flips.
`CalendarPagerValueProvider` and `SnapPager.Root` now mount only around
`CalendarPages` inside `CalendarPageContent`, so only the view area changes
while preserving the carried date, grid scroll hour, and `calendar.view` trace.

## How it was found

Observed during dev verification of #14435 when stepping across all desktop and
phone calendar view pairs and inspecting frame captures.

## Prevention

`CalendarWorkspaceNavigation.test.tsx` renders the workspace navigation host
without mocks and verifies that a sidebar probe stays mounted (same DOM node,
one mount, zero cleanups) across Grid → Grid → Agenda → Grid and route-driven
switches while carrying the active date, grid scroll position, and captured
navigation controls.

## Prior art

- [#11964](https://github.com/macro-inc/macro/pull/11964): introduced separate
  `AgendaNavigation` and `CalendarGridNavigation` wrappers around
  `WorkspaceContent` under `<Show when={gridView()}>`.
- [#14435](https://github.com/macro-inc/macro/pull/14435)
  (`postmortems/2026/2026-12-07-pr14435-build-only-the-visible-page-when-the-view-changes.md`):
  staged grid page builds on view switches while leaving Agenda switches out.
- [#14420](https://github.com/macro-inc/macro/pull/14420)
  (`postmortems/2026/2026-12-06-pr14420-build-only-the-visible-page-when-the-calendar-opens.md`):
  staged grid page builds on open so returning from Agenda builds only the
  visible grid page first.

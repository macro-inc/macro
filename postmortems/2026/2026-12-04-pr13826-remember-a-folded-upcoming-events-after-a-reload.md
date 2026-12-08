---
pr: 13826
title: "fix(calendar): remember a folded Upcoming events after a reload"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/primitives/create-sidebar-section-open.test.ts"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/primitives/create-sidebar-section-open.ts"
  - "apps/web/src/features/calendar-view/views/booking-links-section.tsx"
  - "apps/web/src/features/calendar-view/views/tasks-section.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): remember a folded Upcoming events after a reload

[#13826](https://github.com/macro-inc/macro/pull/13826), merged 2026-12-04.

## Symptom

Folding Upcoming events in the desktop Calendar sidebar lasted only until the next load; the other sections (Tasks, Booking links, Calendars) stayed folded.

## Root cause

`UpcomingEventsSection` kept its open state in a component-local `createSignal(true)`, while the other sections persisted theirs per account through `createCollapsedSidebarSectionsStorage`.

## Fix

`createSidebarSectionOpen` (calendar-view primitives) persists one section's open state per account and rereads it when the account changes. Upcoming events, Tasks and Booking links all use it, with the storage keys Tasks and Booking links already had.

## How it was found

A user report.

## Prevention

`create-sidebar-section-open.test.ts` folds a section, remounts it as a reload does, and checks it stays folded, that other sections and another account start open, and that a reopened section stays open. Every desktop section and account group folds through that one primitive. The PR first added a browser suite check, which went when #14544 removed the stubbed calendar-view suites.

## Prior art

- [#9637](https://github.com/macro-inc/macro/pull/9637): the Agents sidebar's Archived section persisted its open state through the shared storage; new collapsible sections should do the same.
- [#9830](https://github.com/macro-inc/macro/pull/9830) and [#6535](https://github.com/macro-inc/macro/pull/6535): sidebar widths held in mounted component state reset on reload until moved onto persisted preferences.
- Lesson: a sidebar preference kept in component state resets on reload; put it on the shared persisted preference.

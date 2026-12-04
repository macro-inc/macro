---
pr: 9240
title: "fix(calendar): decouple mini calendar navigation"
date: 2026-10-30
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): decouple mini calendar navigation

[#9240](https://github.com/macro-inc/macro/pull/9240), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Browsing the mini calendar currently moves the main calendar and closes the navigation overlay in narrow panes, interrupting date navigation.

## Fix

- Keep mini-calendar month browsing and keyboard focus independent of the main calendar.
- Navigate the main calendar only when a day is selected, without closing the sidebar.
- Preserve selected-day and week highlighting without resetting the browsed mini-calendar month.
- Update the calendar walkthrough.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

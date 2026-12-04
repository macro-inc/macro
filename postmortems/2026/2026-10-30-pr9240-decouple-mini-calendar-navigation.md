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
source: enriched
---

# fix(calendar): decouple mini calendar navigation

[#9240](https://github.com/macro-inc/macro/pull/9240), merged 2026-10-30.

## Symptom

Browsing mini-calendar months moved the main calendar and closed the sidebar overlay on narrow layouts.

## Root cause

The sidebar treated mini-calendar browsing and focus as main calendar navigation.

## Fix

Separate mini-calendar navigation in `apps/web/src/features/calendar-view/components/CalendarSidebar.tsx`. Move the main calendar on day selection and preserve sidebar state and date highlighting.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

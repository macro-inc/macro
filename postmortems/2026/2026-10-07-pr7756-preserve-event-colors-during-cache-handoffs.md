---
pr: 7756
title: "fix(calendar): preserve event colors during cache handoffs"
date: 2026-10-07
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/CalendarBlockAdapter.tsx"
  - "apps/web/src/features/calendar-view/calendar-call-sidebar.tsx"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/availability/use-availability-ranges.ts"
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-sources.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/EventPreview.tsx"
  - "apps/web/src/lib/queries/calendar/calendars.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/handoff.test.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calendar): preserve event colors during cache handoffs

[#7756](https://github.com/macro-inc/macro/pull/7756), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calendar reloads could briefly paint events in the default blue, clear them during a REST/GraphQL handoff, then repaint them in their configured colors. Wait for calendar metadata before the first event paint, and retain occurrences and calendar names/colors when only the transport changes. Changing the user or date range still clears old events.

Seed the new occurrence reader with the same user and date range as writable cached data, so optimistic edits and rollback remain visible while fresh data loads. Update the grid, upcoming agenda, event previews, and related occurrence consumers to use the same retention contract. Empty or failed calendar metadata still permits fallback event rendering.

Validation:
- 125 focused tests passed, including delayed metadata, both transport handoffs, date/account changes, optimistic edits, rollback, and newly mounted readers.
- Browser verification with the production CalendarGrid and CalendarLoadingSkeleton confirmed correct first-paint colors and no event hiding during handoff.
- Verified the deployed full app on build `2.5.0+9c90986f`: first load and reload reveal four correctly colored events with no subsequent blanking, hidden events, default-color flash, or loading-skeleton restart.
- `just check` and type-checking all 15 changed TypeScript files passed.
- Full CI passed, including build, tests, TypeScript, lint, import cycles, and conventions.

Review availability: Cursor Bugbot is disabled for this repository, as confirmed by its response to `bugbot run`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx`
- `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts`
- `apps/web/src/lib/queries/calendar/tests/handoff.test.tsx`

## Prior art

_not recorded_

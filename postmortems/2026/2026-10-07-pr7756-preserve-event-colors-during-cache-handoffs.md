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
source: enriched
---

# fix(calendar): preserve event colors during cache handoffs

[#7756](https://github.com/macro-inc/macro/pull/7756), merged 2026-10-07.

## Symptom

Calendar events could paint in default blue, disappear during a cache handoff, and then return with the correct colors.

## Root cause

Occurrences could render before calendar metadata and were dropped while switching between REST and GraphQL readers.

## Fix

Use the shared occurrence retention path to wait for metadata on first paint and keep data across a transport-only change. Seed the new reader with writable cached occurrences for the same account and range.

## How it was found

_not recorded_

## Prevention

Cover delayed metadata and handoffs in `use-calendar-occurrence-data.test.tsx`, `upcoming-calendar-events.test.ts`, and `apps/web/src/lib/queries/calendar/tests/handoff.test.tsx`.

## Prior art

- [#7734](https://github.com/macro-inc/macro/pull/7734): changed calendar reads during local cache startup.

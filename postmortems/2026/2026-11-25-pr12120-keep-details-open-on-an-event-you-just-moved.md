---
pr: 12120
title: "fix(calendar): keep details open on an event you just moved"
date: 2026-11-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep details open on an event you just moved

[#12120](https://github.com/macro-inc/macro/pull/12120), merged 2026-11-25.

## Symptom

Calendar event details opened immediately after a drag could close when the move saved.

## Root cause

The moved event retained its ID but received a new occurrence key. `refreshSelectedEventFromPage` treated the old key's disappearance as removal.

## Fix

Pass the landed occurrence key from the move result and update the focused target in `calendar-view.tsx`. The details follow the moved event when its old page entry disappears.

## How it was found

_not recorded_

## Prevention

Updated `calendar-view.test.tsx`, `CalendarViewContext.test.tsx`, and `graphql/tests/mutations.test.ts`.

## Prior art

- [#12098](https://github.com/macro-inc/macro/pull/12098): Made details follow a newly created event to its saved occurrence.

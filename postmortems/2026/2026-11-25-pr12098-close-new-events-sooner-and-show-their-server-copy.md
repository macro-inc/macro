---
pr: 12098
title: "fix(calendar): close new events sooner and show their server copy"
date: 2026-11-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-call-sidebar.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/optimistic.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): close new events sooner and show their server copy

[#12098](https://github.com/macro-inc/macro/pull/12098), merged 2026-11-25.

## Symptom

The event creator could take over a second to close. Newly opened details could briefly lack the server fields or show an extra Original time line.

## Root cause

Create read a live calendar list before queueing and selected the temporary occurrence until the grid query refreshed. The local time record carried the viewer zone as an original zone.

## Fix

The editor passes its chosen calendar into create, and `landCreate` provides the server occurrence for immediate selection replacement. `graphqlOccurrenceTimeRecord` omits the original zone from locally drawn times.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/components/CalendarViewContext.test.tsx` and `EventDetails.test.tsx` cover selection and details. `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.browser.e2e.ts` covers the create handoff.

## Prior art

None found.

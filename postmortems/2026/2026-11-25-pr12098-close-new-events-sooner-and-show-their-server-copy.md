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
source: backfilled
---

# fix(calendar): close new events sooner and show their server copy

[#12098](https://github.com/macro-inc/macro/pull/12098), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Since the event dialog closes once a create is saved locally and queued, three things still held it or its result back:

- **The close could still take over a second.** Before queueing, the create read the calendar list from the cache (cache-only) to build its local copy. That query shares the calendar list's live query, which re-reads on every visible cache change, so a re-read was often in flight. The create then waited for it, behind every other cache read queued ahead of it.
- **Opened details stayed on the local copy for seconds.** An event opened right after Create kept showing the browser's copy until the calendar's occurrence reads redrew the grid with the server's event. That copy has no join link, no organizer or attendee rows and no RSVP footer, and the URL kept no event id. The create's own answer already carried the server's event and occurrences.
- **A stray "Original time" line.** A local copy, new or just moved, showed "Original time: … · <zone>" in every browser time zone. The editor sends the viewer's time zone with the time, and the local occurrence kept it. The server keeps a time zone on the event only; its occurrences never carry one, so the saved event never shows the line.

## Fix

- The editor hands the create the calendar its dialog shows (`calendar` on the create's args; local only, never sent). The create builds its local copy from it and reads the calendar list only when no calendar was passed or it names a different one.
- When the create's answer lands, `landCreate` keeps the server's copy of the occurrence that was drawn locally. An open selection on the local id moves to that copy at once: details, URL, and server id for later writes. The grid's own copy replaces it when the grid draws it.
  - Until then the details stay open while the page still draws the local copy, and that chip, or its row in the calls sidebar, stays the selected one.
  - Re-opening the local chip names the server id.
- Every locally drawn occurrence takes its time from one helper (`graphqlOccurrenceTimeRecord`) that drops the time zone: the create's, a moved standalone event's, and a moved single occurrence's. The event record keeps its time zone, as the server's does.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/CalendarViewContext.test.tsx`
- `apps/web/src/features/calendar/components/EventDetails.test.tsx`
- `apps/web/src/features/calendar/hooks/use-event-editor.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts`

## Prior art

_not recorded_

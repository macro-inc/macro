---
pr: 12053
title: "fix(calendar): close the event dialog once the save is queued"
date: 2026-11-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create-adapters.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.html"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/playwright.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/vite.config.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): close the event dialog once the save is queued

[#12053](https://github.com/macro-inc/macro/pull/12053), merged 2026-11-24.

## Symptom

The calendar event dialog could keep spinning for seconds even after the saved event
appeared on the grid.

## Root cause

The dialog awaited the durable queue attempt and TanStack mutation settlement, including
the occurrence refresh, after the local write was already available.

## Fix

`apps/web/src/features/calendar/hooks/use-event-editor.ts` lets the dialog close on
local queue acceptance from `apps/web/src/lib/queries/calendar/graphql/mutations.ts`.
The write continues after the dialog closes, with later errors and event identity
handled by the calendar host.

## How it was found

Browser timing on development showed the queue attempt and occurrence refresh accounting
for most of the wait.

## Prevention

`apps/web/src/features/calendar/hooks/use-event-editor.test.ts` and
`apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts` cover acceptance and
settlement. The calendar creation browser test in
`apps/web/src/lib/graphql-cache/worker/browser-test/` covers the dialog flow.

## Prior art

None found.

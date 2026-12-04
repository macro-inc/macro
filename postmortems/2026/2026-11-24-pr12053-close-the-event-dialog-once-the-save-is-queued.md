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
source: backfilled
---

# fix(calendar): close the event dialog once the save is queued

[#12053](https://github.com/macro-inc/macro/pull/12053), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Pressing **Create event** in the calendar's new-event dialog kept the button's spinner on for several seconds, though the event was already drawn on the grid. With the calendar cache on, the dialog awaited the whole write: the durable queue's attempt (server round trip, then the queue's own post-reply step), and then the create mutation's `onSettled` occurrence refresh, which TanStack's `mutateAsync` waits for. The server and the calendar provider took well under a second; the rest was spent in the browser after the event was already saved locally.

Measured on dev with a build of this branch and of `main`, served under the dev origin in an isolated browser context, from the click to the dialog leaving the page:

| Save | Before | After |
| --- | --- | --- |
| New out-of-office event | 3.5 s (queue attempt 1.3 s, then the occurrence refresh 1.8 s) | 0.41 s |
| New event with a Macro call | 2.9 s | 0.20 s |
| Title edit of an event with a Macro call | 2.0 s (update round trip, then the call sync) | 0.24 s |
| New event the server refuses | n/a | 0.28 s, then the error and the event leaving the grid at 0.92 s |

## Fix

The dialog now closes once the write is saved locally and queued, the moment the queue installs it (`onEnqueued`), and the mutation keeps running behind it. This follows the property side panel: a bulk property save releases its picker on `onAccepted` (written to the cache and queued) and reports a later failure through its normal error flow. It also matches the calendar's own offline path, where a create that waits behind older writes already returned at once.

```
before: click ─ enqueue ─ send ─────── reply ─ commit ─ occurrence refresh ─ close
after:  click ─ enqueue ─ close
                        └ send ─────── reply ─ commit ─ (refusal: toast, event removed)
```

A new event lives under a client id (also its idempotency key) until the server's reply replaces it. An event opened in that window finds its server id the way `executeGraphqlCreate` already did after a retired response: through the cache's local-to-server identity alias. When the reply carries the event, the create's own payload gives the id directly.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/CalendarViewContext.test.tsx`
- `apps/web/src/features/calendar/hooks/use-event-editor.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create-adapters.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.html`
- `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/playwright.config.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/vite.config.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts`

## Prior art

_not recorded_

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
source: backfilled
---

# fix(calendar): keep details open on an event you just moved

[#12120](https://github.com/macro-inc/macro/pull/12120), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

On the Calendar grid, details opened on an event right after dragging it closed by themselves about a second later, once the move saved. Regular and out-of-office events both did it. A moved event keeps its id, but the grid keys an occurrence by its start (the server derives the key from it), so the save's answer replaces the occurrence the details are keyed to. When that occurrence left the page, `refreshSelectedEventFromPage` closed the details.

## Fix

This follows how details opened on a just-created event follow it to its server copy (#12053, #12098). Here the move's own answer says which occurrence replaced the moved one, and the details follow it there:

```
drop ── queue holds the move (moving guard) ── answer ── announce moved → replacing ── range commit ── guard released
         details on the moved occurrence stay open        open details take it as their    details land on the replacing
                                                          follow target                    occurrence's chip once drawn
```

- **Announce:** `executeGraphqlUpdate` finds the occurrence a time change moves to a new key: a standalone event's only occurrence. When the answer is committed and carries one live occurrence under another key, it announces the move before the range commit drops the old occurrence. A resize keeps the start and the key, so nothing is announced. A series instance keeps its provider's original start as its key, so its details already stay on it.
- **Guard:** while the queue holds a move, details on the moved occurrence stay open even when the page no longer draws it, so a change-log update that lands before the answer cannot close them. The guard counts the moves of each occurrence, so a second move behind the first doesn't release it early.
- **Follow:** the announced move becomes a follow target on the open selection whose occurrence it moved, or whose target it moved again before the page drew it. `refreshSelectedEventFromPage` lands on the page's copy of that target through `selection.land`, the path a landed create takes: a grid selection takes the new chip, and a list selection stays on its row. Until the page draws the target, the details stay on what the page draws. Selecting, closing or landing clears the target, so no later selection can be steered by an older move.
- **URL:** the URL keeps naming the event. A landing also names its occurrence now, and the view drops any locator that doesn't name it: a link's occurrence key, or the dates a Home row carries.

When the answer cannot say which occurrence replaced the moved one, nothing is announced, and the details close as before once the old occurrence leaves the page. That covers a whole series moved, an answer the queue holds and a refused move.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/calendar-view.test.tsx`
- `apps/web/src/features/calendar/components/CalendarViewContext.test.tsx`
- `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/calendar-create.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts`

## Prior art

_not recorded_

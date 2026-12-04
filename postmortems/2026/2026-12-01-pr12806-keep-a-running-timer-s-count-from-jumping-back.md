---
pr: 12806
title: "fix(time-tracking): keep a running timer's count from jumping back"
date: 2026-12-01
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/core/timer-clock.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer-cache.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.ts"
  - "apps/web/src/features/time-tracking/queries/timer.ts"
  - "apps/web/src/features/time-tracking/task-timer-tool.tsx"
  - "apps/web/src/features/time-tracking/views/mobile/task-time-sheet.tsx"
  - "apps/web/src/features/time-tracking/views/task-time-desktop.tsx"
  - "apps/web/src/features/time-tracking/views/task-timer-button.test.tsx"
  - "apps/web/src/features/time-tracking/views/task-timer-button.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(time-tracking): keep a running timer's count from jumping back

[#12806](https://github.com/macro-inc/macro/pull/12806), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A running timer could look as if it had restarted: on coming back to a task, every surface that shows it (the task's top bar button, the Time pill, the sidebar rail, the phone banner) counted up from about 0:00 again, although the time it later logged was right.

The count corrects for the device's clock with the server's time in the running-timer reply (`serverNow`), paired with the moment the page handles that reply. The pairing ran whenever the reply's data showed up as not stale, which includes copies the normalized cache hands out again later: a re-read held while the tab was hidden (`deferred-query-rereads.ts`), another tab's reply, or the query running again from the cache after urql replays the shown answer as stale. The stored server time was then paired with the current device time, so the count moved back by the copy's age; when the copy was the Start reply, back to about 0:00.

## Fix

- `createRunningTimerQuery` takes the server's time in `onResult`, only from results the server just sent this page (source `live-network`, or no cache exchange, and not stale; the test `lib/queries/email/focus.ts` uses for open reads). The device time it pairs with is halfway through the request (`requestedAt` from the cache metadata), and a reply slower than ten seconds is not used: its request waited out a frozen page or a sleeping device. The offset is derived from that reading instead of an effect over `serverNow` and `fresh`.
- The count also redraws on `visibilitychange`, so a page that was hidden shows the current count on its first frame back rather than when its throttled interval next fires.
- A task's Start (the top bar button, the Time popover and sheet) waits for the server's answer to this page's read of the running timer, or for that read to fail, and the phone title menu leaves its timer row out until then. Before, Start was offered as soon as a cached copy showed, and a copy that missed a timer started on another device let a press stop and save that timer and start a new one at 0:00.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/primitives/running-timer-cache.test.ts`
- `apps/web/src/features/time-tracking/primitives/running-timer.test.ts`
- `apps/web/src/features/time-tracking/views/task-timer-button.test.tsx`

## Prior art

_not recorded_

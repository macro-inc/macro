---
pr: 11101
title: "fix(split-layout): open pushes for a channel behind the front pane"
date: 2026-11-17
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/README.md"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
severity: user-facing
source: backfilled
---

# fix(split-layout): open pushes for a channel behind the front pane

[#11101](https://github.com/macro-inc/macro/pull/11101), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

On the native iOS app, a warm push tap for a channel that is already open in a pane behind the front one failed every time with "Failed to open notification.". Datadog logged it as `RangeError: Maximum call stack size exceeded` (`surface: notification-navigation`). In the last month this hit 10+ iOS users. A bad overflow could also leave the split layout no longer following the router. Views still switched, but no channel, agent or other item opened until the app was relaunched.

Fixes https://macro.com/app/task/01a1ea9f-ffd3-7a1e-9c7d-979cae5425c8 and https://macro.com/app/task/01a1ea8b-472d-7c42-a91c-a7cc2e0a2ac0.

## Fix

Stacked panes (native mobile) show only the front split. Activating a covered split moves its pane to the front through the router, then re-enters `activateSplit`. That call assumed the move had already reordered `state.splits`. The splits follow the router's pane order only when the layout's `createComputed` runs. Inside a Solid effect or `batch` it runs after the activation returns, and while the router commits another navigation `router.move` waits. The re-check then failed every time:

```
before                                   after
activateSplit(id)                        activateSplit(id)
  └ covered → bringToFront(id)             └ covered → bringToFront(id)
      router.move(id, front)                   router.move(id, front)
      activateSplit(id)                        setActiveSplit(id)
        └ still covered → bringToFront …   splits reorder when the move lands
          (until the stack overflows)
```

A native tap opens inside `PendingNotificationNavigationEffect`'s effect, and `navigateToChannelMessage` / `openSplitIfNotOpen` call `existing.activate()` on the open split. So every warm tap for a covered channel recursed. In-app taps run in event handlers, where the reorder is synchronous, so they didn't. Cold starts build a fresh stack.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts`
- `apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts`

## Prior art

_not recorded_

---
pr: 11486
title: "fix(mobile): fold done rows and their dividers away on touch"
date: 2026-11-20
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/SwipableRow.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/InboxListEntity.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/playwright.config.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.browser.e2e.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.html"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/swipe-done.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/swipe-done.html"
  - "apps/web/src/features/notifications-inbox/browser-test/swipe-done.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(mobile): fold done rows and their dividers away on touch

[#11486](https://github.com/macro-inc/macro/pull/11486), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

On touch, marking a notification done should fold the row's height away (the shared `SwipableRow` grid goes from `1fr` to `0fr`) so the rows below slide up. Three things broke that:

- In the touch Notifications tab's Signal/Noise list (`HomeList`), each row drew its hairline divider outside the part that folds. A folding row left a 1px line on the row above until the feed dropped it. Rows the work feed keeps after a done (the viewer's own work) stayed folded, with only that line showing, so lines piled up with each swipe.
- In every list that folds rows, the swipe fly-out's delayed reset snapped the row's content back into view while the row was still folding.
- The unified Notifications view (behind `enable-unified-notifications`) never wired its swipe rows to the fold, and its feed hides a done row at once, so the row unmounted before it could animate.

Task: https://macro.com/app/task/01a1f4bb-b3d8-744e-9160-d2f44aee8f21

## Fix

- `InboxListEntity` draws its divider inside the swipe row, so it folds with the row.
- `toEntityActionListState` takes an `expand` callback. `HomeList` maps the entity to its occurrence rows, as it does for collapse. `executeWithSoup` unfolds, once the done settles, the rows a delegating list completed but still shows.
- `SwipableRow`:
  - The fly-out's delayed reset leaves a collapsing row's content swiped off.
  - With reduced motion there is no grid transition and no wait.
  - State is held only for mounted rows, so a virtualized row that was off screen, or one that unmounted mid-fold, can't come back folded.
  - The new `expandRow` (through `setExpandEntity`) unfolds a row the list kept.
- The unified Notifications view folds a done row (swipe, a row button that completes it, or one notification of an unfolded stack) before its feed hides it. When a stack drops to one notification, both unfolded cards fold together. A row its feed keeps unfolds again, and a second `e` press mid-fold is ignored. Desktop removes rows at once, as before.
- Bulk Clear still removes rows without animating them.
- Two backend-free phone regressions:
  - `signal-swipe-done.browser.e2e.ts` renders the Signal rows wired as in `HomeList`, through the real mark-done action and list adapter. It checks that a row's divider folds with it, and that fast consecutive swipes leave no lines while a kept row unfolds to rest.
  - `swipe-done.browser.e2e.ts` covers the unified view: the fold over frames before the feed takes the row, no jump below, Undo, stacks, kept rows, and reduced motion.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/playwright.config.ts`
- `apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.browser.e2e.ts`
- `apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.html`
- `apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/swipe-done.browser.e2e.ts`
- `apps/web/src/features/notifications-inbox/browser-test/swipe-done.html`
- `apps/web/src/features/notifications-inbox/browser-test/swipe-done.tsx`

## Prior art

_not recorded_

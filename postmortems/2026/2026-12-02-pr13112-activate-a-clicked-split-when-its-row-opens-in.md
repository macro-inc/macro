---
pr: 13112
title: "fix(split-layout): activate a clicked split when its row opens in place"
date: 2026-12-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/focus-browser-test/fixture.tsx"
  - "apps/web/src/components/app/split-layout/focus-browser-test/split-focus.browser.e2e.ts"
  - "apps/web/src/components/app/split-layout/focus-browser-test/stand-ins/split-panel.tsx"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker-order.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(split-layout): activate a clicked split when its row opens in place

[#13112](https://github.com/macro-inc/macro/pull/13112), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

With two splits open, clicking a row in the split that isn't active opened the item there but left the other split active, so keys kept going to the other split. On dev it happened on every try in Tasks and Mail (lists that open a row in place), and never in Notifications, Home or Search, which open the row in a preview beside the list.

A trace of one click shows why. The press focuses the row, the click opens the item, and the open removes the row about 40 ms later. Focus falls to the page before the split focus tracker's 40 ms timer acts on the row's focus, and a removed row no longer belongs to any split, so nothing activates the split that was clicked.

## Fix

The split focus tracker records two things as they happen: the split a primary press lands in, and the split focus last entered. When it later sees focus on the page (nothing focused), it activates the pressed split if all of these hold:

- the press moved focus into its own split;
- focus was lost within a second of the press;
- no split was activated after the press, such as the new split a Shift-click opens or another split brought forward;
- the pressed split is on screen.

Both records come from synchronous capture-phase listeners. The tracker's effects can run hundreds of milliseconds late while a split renders, so they can miss the row's focus entirely.

The press alone isn't enough. About 130 controls prevent focus on mousedown so focus stays where it is, among them the split header's previous and next item buttons. Activating on any press would make such a split active while the keyboard stayed in another one.

The split focus browser suite's fixture now mounts the app's global focus listener, as the app's layout does. Without it the tracker never saw focus in that suite.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/focus-browser-test/split-focus.browser.e2e.ts`
- `apps/web/src/components/app/split-layout/tests/splitFocusTracker-order.test.ts`

## Prior art

_not recorded_

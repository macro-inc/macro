---
pr: 13093
title: "fix(split-layout): keep a new split active after a late press focus"
date: 2026-12-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/focus-change-time.test.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker-order.test.ts"
  - "apps/web/src/lib/signals/focus.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(split-layout): keep a new split active after a late press focus

[#13093](https://github.com/macro-inc/macro/pull/13093), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

After a shift-click opens a new split, the split the click came from sometimes stays active while the keyboard is in the new split, so keys go to the split the person isn't looking at. On dev it happened in 2 to 5 of 6 shift-clicks from the Tasks list, and also from Search and Mail.

Timestamp logpoints showed why. The split focus tracker decides with two effects: one notes when the active split changed, and one starts its 40 ms timer to activate the split holding focus. While the new split renders, both run 150 to 300 ms late. The press's own focus change in the list happened before the new split's activation, but the tracker handled it after. Its 90 ms "just activated" window was measured from when the late effect ran, so the stale focus passed the check and re-activated the old split.

## Fix

The tracker now compares when things happened instead of when its effects run:

- The global focus listener (`@app/signal/focus`) records when focus moved, at the focus event (`lastFocusChangeAt`).
- The layout manager records when the active split changed, as it changes (`lastActivatedAt`).
- The tracker's timer lets a focus change claim activation only if it came more than 90 ms after the latest activation. Focus from before the activation is ignored, such as the press that opened the split. So is focus that lands just after it, such as a menu or dialog handing focus back to its trigger as it closes. This keeps what the old window was for, measured on event times.

A split's own focus after an open still lands in the activated split, so it changes nothing, and that includes the focus a reused split takes after a shift-click.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/focus-change-time.test.ts`
- `apps/web/src/components/app/split-layout/tests/splitFocusTracker-order.test.ts`

## Prior art

_not recorded_

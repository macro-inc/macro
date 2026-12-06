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
source: enriched
---

# fix(split-layout): keep a new split active after a late press focus

[#13093](https://github.com/macro-inc/macro/pull/13093), merged 2026-12-02.

## Symptom

Shift-clicking to open a new split could leave the old split active even after the keyboard moved to the new pane.

## Root cause

The tracker timestamped activation and focus when late reactive effects ran, so it could misorder the old press and new activation.

## Fix

Record focus and activation timestamps at their sources. The tracker activates a focused split only when its focus event occurred sufficiently after the last activation.

## How it was found

Timestamp logpoints showed both effects running late during split rendering.

## Prevention

Added focus timing and ordering cases in `split-layout/tests/focus-change-time.test.ts` and `splitFocusTracker-order.test.ts`.

## Prior art

None found.

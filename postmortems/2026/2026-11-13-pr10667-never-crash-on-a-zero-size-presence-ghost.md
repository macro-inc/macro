---
pr: 10667
title: "fix(canvas): never crash on a zero-size presence ghost"
date: 2026-11-13
area: "canvas"
crates:
  - "graphics"
paths:
  - "packages/graphics/src/loro/solid/ghost.ts"
  - "packages/graphics/src/loro/solid/index.tsx"
  - "packages/graphics/tests/presence-ghost.test.ts"
severity: user-facing
source: backfilled
---

# fix(canvas): never crash on a zero-size presence ghost

[#10667](https://github.com/macro-inc/macro/pull/10667), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

An AI canvas edit animates a newly created bounds-only shape (such as an artifact) from 0x0. Its first presence frame made the overlay build a 0x0 rectangle; box geometry rejects non-positive sizes, so `GhostShape` threw during render and the open canvas showed "This canvas couldn't be displayed / Invalid rectangle geometry" until reload. Presence is peer wire data, and presence motion can also spring a size to 0, so a ghost with a bad size or geometry must never take down the canvas.

## Fix

- Move ghost item construction into `presenceGhostItem` (`packages/graphics/src/loro/solid/ghost.ts`). It clamps both the item and bounds-only branches to a minimum size (the bounds-only branch previously had no clamp) and returns `undefined` for geometry no shape accepts.
- `GhostShape` renders the shape only when it has an item.
- Regression tests for zero-size ghosts and malformed ghosts.

The worker's grow-from-zero animation is left as is; the overlay now tolerates it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/graphics/tests/presence-ghost.test.ts`

## Prior art

_not recorded_

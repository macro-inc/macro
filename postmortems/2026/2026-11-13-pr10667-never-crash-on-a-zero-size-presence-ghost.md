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
source: enriched
---

# fix(canvas): never crash on a zero-size presence ghost

[#10667](https://github.com/macro-inc/macro/pull/10667), merged 2026-11-13.

## Symptom

An AI canvas edit could leave the open canvas displaying “Invalid rectangle geometry” until reload.

## Root cause

`GhostShape` constructed a rectangle directly from a bounds-only presence frame. A newly animated item could supply zero dimensions, which the geometry rejected during render.

## Fix

`ghost.ts` adds `presenceGhostItem` to clamp both shape and bounds dimensions and skip unsupported geometry. `GhostShape` renders only when construction returns an item.

## How it was found

_not recorded_

## Prevention

`packages/graphics/tests/presence-ghost.test.ts` covers zero-size and malformed ghosts.

## Prior art

None found.

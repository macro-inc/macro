---
pr: 7030
title: "fix(agents): don't grow the composer from zero after an offscreen mount"
date: 2026-09-25
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): don't grow the composer from zero after an offscreen mount

[#7030](https://github.com/macro-inc/macro/pull/7030), merged 2026-09-25.

## Symptom

On a cold load of Home (`/app/inbox`), the composer surface slides open from 0px to its full height about 200ms after the page appears.

`ChatComposer` pins the surface height to its content's `ResizeObserver` readings, with `transition-[height]`. On a cold load the `QuickAccess.root` Suspense holds the whole app offscreen. The observer's first reading arrives while the content is detached: `isConnected: false`, height 0. The surface is pinned to `0px`, and when the tree attaches the next reading (for example 122px) animates up from nothing.

## Root cause

_not recorded_

## Fix

Ignore readings from detached content. The surface keeps its `auto` height until the first real measurement. Switching from `auto` to a pixel height doesn't transition, so the composer appears at its size. Later resizes, such as expanding to the coding layout, still animate.

## How it was found

_not recorded_

## Prevention

- New `ChatComposer` test: a detached zero reading leaves the height unset, and the attached reading pins it. It fails on `main`.
- Browser (local dev, `/app/inbox`), with the temporary log removed before commit:
  - A temporary observer log on `main` showed readings `0 (isConnected: false)` then `122 (connected)`.
  - On this branch the surface paints at 49px with no 0→h slide. The remaining 49→122 is the agent-layout swap fixed separately in #7029.
- `just check` passes.

## Prior art

_not recorded_

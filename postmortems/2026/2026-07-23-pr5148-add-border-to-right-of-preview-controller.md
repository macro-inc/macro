---
pr: 5148
title: "fix(split-layout): add border to right of Preview Controller"
date: 2026-07-23
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
severity: user-facing
source: backfilled
---

# fix(split-layout): add border to right of Preview Controller

[#5148](https://github.com/macro-inc/macro/pull/5148), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Closes MACRO-2615.

The Preview Pair previously had no divider at the seam between its panels (the controller dropped `border-r`, the viewer dropped `border-l`). The seam border now belongs to whichever member of the pair is active:

- **Controller active** — the controller keeps a solid right border; the viewer's left edge is borderless.
- **Viewer active** — the viewer keeps a solid left border; the controller's right edge is borderless.

The active member's seam edge picks up the pair's existing focus treatment (solid style, active edge color), and the inactive member's seam edge is removed so the line never doubles. When neither member is active (focus is in another split), the seam disappears and the pair keeps its merged drawer look. Seam corners stay squared via `rounded-l-none` / `rounded-r-none`.

Session: https://claude.ai/code/8b27e93e-2d49-5872-ac30-bd4a1259466b

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

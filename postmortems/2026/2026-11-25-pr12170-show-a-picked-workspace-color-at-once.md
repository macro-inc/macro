---
pr: 12170
title: "fix(onboarding): show a picked workspace color at once"
date: 2026-11-25
area: "onboarding"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/features/setup/components/WorkspaceIntro.tsx"
  - "apps/marketing/src/features/setup/components/workspace-intro.css"
  - "apps/web/src/features/onboarding/components/workspace-intro.css"
  - "apps/web/src/features/onboarding/components/workspace-intro.tsx"
severity: user-facing
source: backfilled
---

# fix(onboarding): show a picked workspace color at once

[#12170](https://github.com/macro-inc/macro/pull/12170), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Picking a workspace color on the first onboarding slide felt laggy on phones: the new color arrived late and in steps instead of on the tap.

The slide eased `--intro-accent` over 220ms. That one property feeds the full-bleed glow, the dot grid, the icon and the burst, so every frame of the ease restyled the slide and repainted all of them, along with the grain that shares their layer.

Measured in a phone-sized Chromium (390px, 3x), per tap:

| | Before | After |
| --- | --- | --- |
| Style passes | ~14 | 1 |
| Raster tasks | 78 (~440ms) | 8 (~44ms) |
| Color fully shown after the tap | 237–289ms | 19–35ms |

## Fix

- `workspace-intro.css`: drop the `@property --intro-accent` registration and its transition, so a picked color swaps in one frame. The accent burst stays as the motion. This applies at every width; the ease was the cost, not the phone layout.
- `workspace-intro.tsx`: a comment on `changeAccent` saying why the accent is not eased.
- The handoff animation still copies `--intro-accent` onto its snapshot; it reads the property's value either way.
- `apps/marketing/src/features/setup/components`: the website's onboarding preview has its own copy of the slide with the same ease; the same change there keeps the two copies alike.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

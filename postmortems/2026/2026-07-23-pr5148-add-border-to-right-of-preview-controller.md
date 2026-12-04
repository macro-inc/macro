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
source: enriched
---

# fix(split-layout): add border to right of Preview Controller

[#5148](https://github.com/macro-inc/macro/pull/5148), merged 2026-07-23.

## Symptom

There was no divider at the seam of the preview pair, even when one panel was active.

## Root cause

`SplitPanel.tsx` suppressed both the controller's right border and the viewer's left border.

## Fix

Keep the active member's seam edge and remove its partner's edge to avoid a double border. Leave both seam edges hidden when neither panel is active.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 4137
title: "fix(core): compensate resize.zone events for browser zoom"
date: 2026-06-16
area: "core"
crates: []
paths:
  - "js/app/packages/core/component/Resize/Resize.tsx"
severity: user-facing
source: enriched
---

# fix(core): compensate resize.zone events for browser zoom

[#4137](https://github.com/macro-inc/macro/pull/4137), merged 2026-06-16.

## Symptom

Dragging a resize gutter at browser zoom could move the layout by the wrong amount.

## Root cause

`Gutter` in `Resize.tsx` used pointer movement without compensating for the resize zone's scale.

## Fix

`Resize.tsx` passes the zone root to `Gutter`, which divides the position delta by the measured scale along the resize axis. Pointer completion clears the stored position and listeners.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

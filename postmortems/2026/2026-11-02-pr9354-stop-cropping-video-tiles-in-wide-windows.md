---
pr: 9354
title: "fix(calls): stop cropping video tiles in wide windows"
date: 2026-11-02
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/channel/Call/tests/call-overlay-muted.test.tsx"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): stop cropping video tiles in wide windows

[#9354](https://github.com/macro-inc/macro/pull/9354), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Participant tiles stretched to fill the whole call area and cameras render with `object-fit: cover`, so on a wide window a 16:9 camera was cropped to a zoomed-in strip.

## Fix

- `ParticipantTileWrapper` now fills its grid cell but caps the tile at 16:9 width using a size container query (`w-[min(100cqw,calc(100cqh*16/9))]`), centering it in wide cells. Taller cells (phones, multi-person grids) keep filling, as before.
- The 120px minimum moves to the cell, since size containment ignores content.
- The local PIP and solo tile go through the same wrapper; callers no longer pass `size-full`.
- A mute-badge test now finds the PIP with `closest()` instead of a fixed DOM depth.
- Updated `docs/agent-guide/calls.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/call-overlay-muted.test.tsx`

## Prior art

_not recorded_

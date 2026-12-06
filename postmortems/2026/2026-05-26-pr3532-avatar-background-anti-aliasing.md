---
pr: 3532
title: "fix(ui): avatar background anti-aliasing"
date: 2026-05-26
area: "ui"
crates: []
paths:
  - "js/app/packages/ui/components/Avatar.tsx"
severity: user-facing
source: enriched
---

# fix(ui): avatar background anti-aliasing

[#3532](https://github.com/macro-inc/macro/pull/3532), merged 2026-05-26.

## Symptom

Image avatars could show a background fringe around the circular edge.

## Root cause

`Avatar.tsx` gave the wrapper a background and rounded both the wrapper and the image.

## Fix

The wrapper background is transparent when it contains an image. The wrapper supplies the rounded clipping for the image.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

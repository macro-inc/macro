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
source: enriched
---

# fix(calls): stop cropping video tiles in wide windows

[#9354](https://github.com/macro-inc/macro/pull/9354), merged 2026-11-02.

## Symptom

Camera video could be cropped to a zoomed-in strip in wide call windows.

## Root cause

`ParticipantTileWrapper` stretched across the available width while the video used `object-fit: cover`.

## Fix

`CallOverlay.tsx` centers tiles and caps their width at 16:9 relative to cell height. The cell retains the minimum height, and local picture-in-picture and solo layouts share the wrapper.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Call/tests/call-overlay-muted.test.tsx` updates badge assertions to tolerate the new wrapper structure.

## Prior art

None found.

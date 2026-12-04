---
pr: 11327
title: "fix(drive): stop showing raw load errors on file previews"
date: 2026-11-18
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
severity: user-facing
source: backfilled
---

# fix(drive): stop showing raw load errors on file previews

[#11327](https://github.com/macro-inc/macro/pull/11327), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When an opened file could not load (for example an image whose download failed),
the file panel printed the raw error under its message:
`ThrownResultError: Network error occurred`. That text means nothing to a user
and exposes internal error classes.

## Fix

- `FileDetailBodyState` (`drive-view/components/FileDetail.tsx`) shows only
  "This <file> couldn’t be displayed." and a **Try again** button. Try again
  reruns the load, which fetches the file again.
- Load failures were already recorded on the `document.load` span. Render
  errors caught by the content's `ErrorBoundary` were recorded nowhere; they
  now go to `Telemetry.error` with `surface`, `doc.type` and `document.id`.
  That button is now **Try again** as well, instead of "Reset".
- Tests: a failed load shows no error text and Try again loads the file; a
  render error reaches telemetry, not the DOM, and Try again re-renders.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/components/FileDetail.test.tsx`

## Prior art

_not recorded_

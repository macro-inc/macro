---
pr: 3009
title: "fix[mobile]: lightbox safe area margin"
date: 2026-05-01
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/app/packages/channel/Media/MediaViewerDialog.tsx"
  - "js/app/packages/core/component/Lightbox.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: lightbox safe area margin

[#3009](https://github.com/macro-inc/macro/pull/3009), merged 2026-05-01.

## Symptom

The mobile lightbox positioned its content using padding for the device safe area.

## Root cause

`Lightbox` applied safe-area insets as inner padding, and the shared safe-area utility
did the same.

## Fix

`js/app/packages/core/component/Lightbox.tsx` and `js/app/packages/app/index.css` use
margins for the safe-area insets. `js/app/packages/channel/Media/MediaViewerDialog.tsx`
also adds horizontal swipe handling for video navigation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2596](https://github.com/macro-inc/macro/pull/2596): Also changes shared image and video viewer control placement.

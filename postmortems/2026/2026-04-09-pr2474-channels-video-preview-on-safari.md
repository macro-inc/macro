---
pr: 2474
title: "fix[channels]: video preview on safari"
date: 2026-04-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Media/MediaVideo.tsx"
  - "js/app/packages/core/component/VideoPreview.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: video preview on safari

[#2474](https://github.com/macro-inc/macro/pull/2474), merged 2026-04-09.

## Symptom

iOS Safari could show a blank video preview in channels and other preview surfaces.

## Root cause

With `preload="metadata"`, the browser loaded metadata without painting the first video frame.

## Fix

Set `currentTime` to a small positive value on `loadedmetadata` in `js/app/packages/channel/Media/MediaVideo.tsx` and `js/app/packages/core/component/VideoPreview.tsx`. Seeking forces Safari to decode a frame.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

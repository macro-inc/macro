---
pr: 2596
title: "fix(channels): update media viewer controls ui"
date: 2026-04-15
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Media/MediaViewerDialog.tsx"
  - "js/app/packages/core/component/Lightbox.tsx"
severity: user-facing
source: enriched
---

# fix(channels): update media viewer controls ui

[#2596](https://github.com/macro-inc/macro/pull/2596), merged 2026-04-15.

## Symptom

Image and video viewers placed controls differently, hid navigation at the ends, and the
video dialog did not close when clicked outside the video.

## Root cause

The video dialog content filled the viewport, and the viewers tied navigation visibility
to adjacent media or pointer activity.

## Fix

`js/app/packages/channel/Media/MediaViewerDialog.tsx` and
`js/app/packages/core/component/Lightbox.tsx` align toolbar, index, and navigation
placement. They keep navigation buttons mounted and disable unavailable actions.
Removing full-viewport dialog content lets outside clicks dismiss the video.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

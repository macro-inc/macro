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
source: backfilled
---

# fix(channels): update media viewer controls ui

[#2596](https://github.com/macro-inc/macro/pull/2596), merged 2026-04-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR updates the controls, toolbar, and index of the media viewer to be in the same position for both videos and images. This also makes it so that you can click on the outside of the video when opened in the dialog to close it. The previous/next buttons are also stable and not removed, they just get disabled.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

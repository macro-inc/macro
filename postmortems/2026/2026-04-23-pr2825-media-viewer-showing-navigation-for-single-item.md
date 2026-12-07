---
pr: 2825
title: "fix(channel): media viewer showing navigation for single item"
date: 2026-04-23
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Media/MediaViewerDialog.tsx"
  - "js/app/packages/core/component/Lightbox.tsx"
severity: user-facing
source: enriched
---

# fix(channel): media viewer showing navigation for single item

[#2825](https://github.com/macro-inc/macro/pull/2825), merged 2026-04-23.

## Symptom

The channel media viewer showed previous and next arrows for a single item.

## Root cause

`MediaViewerDialog.tsx` did not pass collection size to its navigation controls, so absent navigation callbacks could disable the buttons without hiding them.

## Fix

`MediaViewerDialog` passes `navigationHidden` when there is only one item. `VideoViewerContent` and `Lightbox.tsx` omit the navigation buttons in that case.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2596](https://github.com/macro-inc/macro/pull/2596): Earlier update to the same media viewer controls.

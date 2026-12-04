---
pr: 8677
title: "fix(channels): use an icon for lightbox video downloads"
date: 2026-10-23
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Media/MediaViewerDialog.tsx"
severity: user-facing
source: enriched
---

# fix(channels): use an icon for lightbox video downloads

[#8677](https://github.com/macro-inc/macro/pull/8677), merged 2026-10-23.

## Symptom

The video lightbox showed a text Download button while the image lightbox used an icon.

## Root cause

`VideoViewerContent` rendered `FileDownloadButton` without its icon-only option.

## Fix

Set `iconOnly` in `features/channel/Media/MediaViewerDialog.tsx`. The shared button retains its accessible label and tooltip.

## How it was found

_not recorded_

## Prevention

Document the icon-only lightbox download convention in `apps/web/AGENTS.md`.

## Prior art

None found.

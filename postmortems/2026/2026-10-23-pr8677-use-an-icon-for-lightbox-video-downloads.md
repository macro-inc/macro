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
source: backfilled
---

# fix(channels): use an icon for lightbox video downloads

[#8677](https://github.com/macro-inc/macro/pull/8677), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

The video lightbox shows a text Download button while the image lightbox uses an icon.

## Fix

- Use the existing icon-only Download button in the video lightbox, preserving its tooltip, accessible label, and mobile menu.
- Record the lightbox convention in the web agent guide.

[Browser screenshot — video lightbox icon and tooltip (tailnet)](http://100.118.55.19:8724/implementation/video-lightbox-icon.png)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

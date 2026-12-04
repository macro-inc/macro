---
pr: 9346
title: "fix(image): pinch to zoom opened images on touch devices"
date: 2026-11-02
area: "image"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-image/browser-test/index.html"
  - "apps/web/src/features/block-image/browser-test/main.tsx"
  - "apps/web/src/features/block-image/browser-test/pinch-zoom.browser.e2e.ts"
  - "apps/web/src/features/block-image/browser-test/playwright.config.ts"
  - "apps/web/src/features/block-image/browser-test/vite.config.ts"
  - "apps/web/src/features/block-image/component/ImageContent.tsx"
  - "apps/web/src/lib/core/component/Lightbox/createZoomModel.ts"
  - "docs/agent-guide/files.md"
severity: user-facing
source: enriched
---

# fix(image): pinch to zoom opened images on touch devices

[#9346](https://github.com/macro-inc/macro/pull/9346), merged 2026-11-02.

## Symptom

Pinching an opened image in Drive or an image split did nothing on touch devices.

## Root cause

`ImageContent.tsx` rendered a plain image while the viewport disabled browser scaling.

## Fix

Use the lightbox zoom model for touch image content with fit sizing, panning, and momentum. Measure the resting layout and resize the image during zoom for sharp WebKit rendering.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-image/browser-test/pinch-zoom.browser.e2e.ts` checks phone and tablet pinch zoom.

## Prior art

None found.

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
source: backfilled
---

# fix(image): pinch to zoom opened images on touch devices

[#9346](https://github.com/macro-inc/macro/pull/9346), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Opened image files (Drive details and image splits) rendered a plain ``, and the app viewport sets `user-scalable=no`, so pinching an image on a phone or tablet did nothing. SVG diagrams, which people open specifically to zoom into, were the most visible case.

## Fix

On touch devices `ImageContent` now uses the same `Zoompinch` engine, zoom model, and momentum as the lightbox:

```
rest:   image at its normal layout size, centered in the pane
pinch:  image grows in place until it fills the pane on an axis ...
        ... then crops; one finger pans, with a glide on release
```

Two WebKit-driven details:

- **Resting size** comes from a hidden copy of the image laid out exactly as before (`max-w-full max-h-full`), observed with a ResizeObserver. The lightbox model's `naturalWidth` measurement reports 300×150 for a viewBox-only SVG, which would have shrunk SVGs that currently fill the pane. Following layout also re-fits on rotation or split resize.
- **Sharp zoom.** WebKit rasterizes an `` at its layout size, so the engine's `scale()` transform magnified that bitmap and zoomed SVGs came out blurry (checked in the iOS Simulator, with or without `will-change`). The engine still does the gesture math, but on each update the image is laid out at its zoomed size and the canvas only translates.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-image/browser-test/index.html`
- `apps/web/src/features/block-image/browser-test/main.tsx`
- `apps/web/src/features/block-image/browser-test/pinch-zoom.browser.e2e.ts`
- `apps/web/src/features/block-image/browser-test/playwright.config.ts`
- `apps/web/src/features/block-image/browser-test/vite.config.ts`

## Prior art

_not recorded_

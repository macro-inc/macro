---
pr: 13897
title: "fix(pptx): keep Present full screen instead of ending it at once"
date: 2026-12-04
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/README.md"
  - "apps/web/src/features/block-pptx/browser-test/fixture.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-present.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/link-dialog.tsx"
  - "apps/web/src/features/block-pptx/components/media-player.tsx"
  - "apps/web/src/features/block-pptx/components/presenter-media.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/shape-gallery.tsx"
  - "apps/web/src/features/block-pptx/components/show-canvas.tsx"
  - "apps/web/src/features/block-pptx/components/slideshow.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-settled-resource.ts"
  - "postmortems/2026/2026-12-04-pr13897-keep-present-full-screen-instead-of-ending-it-at-once.md"
severity: user-facing
source: written
---

# fix(pptx): keep Present full screen instead of ending it at once

[#13897](https://github.com/macro-inc/macro/pull/13897), merged 2026-12-06.

## Symptom

Clicking Present in an uploaded deck went full screen and immediately
dropped back to the editor, so a deck could not be presented.

## Root cause

`ShowCanvas` loaded each slide with `createResource` keyed on the slide,
pixel width and layering, and read it in JSX (`data-slide-index`) and in
`createEffect(on(shown, …))`. In the app the block sits under
split-layout's `<Suspense>`. Every new load (the resize from entering full
screen, any slide change) suspended that boundary, which took the whole
block out of the document. The browser left full screen because its element
was gone, and `SlideShow`'s `fullscreenchange` handler treated that as the
presenter's Esc and ended the show.

## Fix

`createSettledResource` reads a resource without suspending: `undefined`
until the first load settles, then the latest value, kept through later
loads. Failed loads are reported to Telemetry. The show canvas, media
players, link regions, link preview and shape gallery read through it. The
show ends on `fullscreenchange` only while its root is still connected.

## How it was found

A user report. Code reading pointed at the resource read under Suspense. A
headed Chromium run in the fixture, once it rendered under Suspense,
recorded the block detaching, then full screen leaving, then the show
ending.

## Prevention

The browser-test fixture now renders under `<Suspense>` like the app.
`pptx-present.browser.e2e.ts` presents, resizes as full screen does, steps
a build, advances, and exits with Esc. It checks that the show never leaves
the document or full screen.

## Prior art

- #2986: a `createResource` refetch suspended a boundary; fixed by reading `.latest` behind an accessor.
- #1394, #6493, #688: reading pending query data suspended a block's top-level fallback; gate or hoist the read.
- #423, #1150, #4785: a child suspending blanked the panel above it; give it its own boundary.
- #6815: the split-layout and SplitPanel boundaries with no local fallback blank the surface (the boundary hit here).

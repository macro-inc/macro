---
pr: 933
title: "fix(web): draw the favicon at its own square size so Safari doesn't squash it"
date: 2026-12-11
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/utils/favicon.ts"
  - "apps/web/src/lib/utils/favicon.test.ts"
severity: user-facing
source: written
---

# fix(web): draw the favicon at its own square size so Safari doesn't squash it

[#933](https://github.com/macro-inc/macro-internal/pull/933).

## Symptom

The browser tab favicon showed the Macro logo squashed: about half as wide as it should be.

## Root cause

`updateFavicon` draws `macro-logo.svg` (or the badge variant) onto a 48x48 canvas through an `<img>`. Both files set `width="100%" height="100%"`, so the image has no natural size; Safari renders it at the 300x150 default and `drawImage` squeezes that into the square canvas. Chrome derives 150x150 from the viewBox and was unaffected.

## Fix

`withPixelSize` rewrites the root `<svg>`'s width and height to the canvas size before the image loads, so every engine renders it square.

## How it was found

User report with a screenshot; the drawn logo's proportions (24x32 in a 48px icon) matched a 300x150 render squeezed into a square.

## Prevention

`favicon.test.ts` checks both logo files get a pixel size on their root element.

## Prior art

None found: earlier favicon fixes (#1205 tab sync, #2717 badge color) touched badge state, not drawing.

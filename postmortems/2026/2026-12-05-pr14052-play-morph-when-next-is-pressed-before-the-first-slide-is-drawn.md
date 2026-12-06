---
pr: 14052
title: "fix(pptx): play Morph when Next is pressed before the first slide is drawn"
date: 2026-12-05
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pptx/primitives/create-show.ts"
  - "apps/web/src/features/block-pptx/primitives/create-show.test.ts"
  - "apps/web/src/features/block-pptx/browser-test/pptx-morph-presenter.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(pptx): play Morph when Next is pressed before the first slide is drawn

[#14052](https://github.com/macro-inc/macro/pull/14052), merged 2026-12-05.

## Symptom

Starting a slide show and pressing Next straight away made the second slide's Morph (or any other transition) play as a cut.

## Root cause

`show-canvas.tsx` takes a transition's starting slide from the slide mounted when the next slide's render begins. `createShow` changed the index on every Next, even while the first slide was still being rendered. The render for slide 2 then started with nothing mounted, and its result replaced slide 1's pending render, so slide 2 appeared with no transition.

## Fix

`createShow` holds a move to another slide until the canvas reports the current slide as drawn (`shown`), then makes it. A second press while it is still drawing goes on at once, so a slide that never draws can't trap the show. A jump drops the held move.

## How it was found

A task from presentation review. A browser test that holds every render reproduces it: the show is on 2 / 9 with nothing drawn.

## Prevention

`create-show.test.ts` covers holding, the second press, and jumps. `pptx-morph-presenter.browser.e2e.ts` holds the renders, presses Next and expects the Morph scene. It fails without the fix.

## Prior art

None found. The `prior-art` search found no earlier fix in the slide show files. `postmortems/2026/2026-08-05-pr5442-task-mode-switch-morph-broken.md` has the same shape in another surface: a mode change sent before a lazily loaded component was ready broke its transition.

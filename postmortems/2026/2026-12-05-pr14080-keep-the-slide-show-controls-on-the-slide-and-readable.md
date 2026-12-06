---
pr: 14080
title: "fix(pptx): keep the slide show controls on the slide and readable"
date: 2026-12-05
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/components/slideshow.tsx"
severity: user-facing
source: written
---

# fix(pptx): keep the slide show controls on the slide and readable

[#14080](https://github.com/macro-inc/macro/pull/14080), merged 2026-12-06.

## Symptom

In a letterboxed or pillarboxed slide show (a phone turned sideways, a 16:10
desktop), the control pill straddled the slide's edge: the part over the black
bars had no visible backing and the white icons over a light slide vanished.

## Root cause

The pill was `absolute bottom-4 left-4` against the full-screen show, not the
fitted slide, with a `bg-[black]/60` fill that matches the bars and is too
thin over a white slide.

## Fix

The pill is placed from the slide's fitted frame (inset from its left edge;
under it when the band below fits, on its bottom edge otherwise) and gets an
opaque dark fill, a light ring and a shadow.

## How it was found

User report while presenting; reproduced with before/after screenshots at
phone and desktop sizes.

## Prevention

None added: the change was limited to the pill's markup and classes. The
existing touch and Present browser tests pass with it.

## Prior art

- [#13621](https://github.com/macro-inc/macro/pull/13621): an overlay chip
  anchored to the stage edge sat on a letterboxed tile with a translucent
  face; fixed with an opaque backing and placement off the content. Same
  lesson here.
- [#6700](https://github.com/macro-inc/macro/pull/6700): a translucent hover
  fill let content show through; keep the base fill opaque.

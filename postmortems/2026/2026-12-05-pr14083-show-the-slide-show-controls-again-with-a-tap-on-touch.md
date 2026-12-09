---
pr: 14083
title: "fix(pptx): show the slide show's controls again with a tap on touch"
date: 2026-12-05
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/components/slideshow.tsx"
severity: user-facing
source: written
---

# fix(pptx): show the slide show's controls again with a tap on touch

[#14083](https://github.com/macro-inc/macro/pull/14083), merged 2026-12-06.

## Symptom

On a phone or tablet, a slide show's controls (previous, counter, next, end)
showed for 2.5 s when the show started and could not be brought back: a tap
turned the slide instead.

## Root cause

The controls were shown only from `pointermove`, which suits a mouse, and the
touch handling made every tap turn the slide (the left third back, the rest
forward), so nothing on touch ever showed them again.

## Fix

A touch tap that is not on a link, a clip or a button now shows or hides the
controls without turning the slide, as in Google Slides and PowerPoint on
phones; they hide again by themselves after 2.5 s, pressing them keeps them up,
and a finger's movement no longer shows them. Swipes still turn the slide.

## How it was found

Phone testing of the slide show while placing the controls (#14080).

## Prevention

`pptx-present-touch.browser.e2e.ts` now checks on a touch phone that the
controls hide by themselves, that taps show and hide them without turning the
slide, and that swipes and the controls' buttons turn it.

## Prior art

- [#13303](https://github.com/macro-inc/macro/pull/13303)
  (`postmortems/2026/2026-12-03-pr13303-open-a-tapped-contact-mention-without-its-hover.md`):
  hover logic ran for touch through synthesized mouse events; branch on
  `pointerType` so touch has its own path. Here the controls had only a mouse
  path (`pointermove`).
- [#14080](https://github.com/macro-inc/macro/pull/14080): same pill; its
  placement from the slide frame and opaque face are kept.

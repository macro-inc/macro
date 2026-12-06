---
pr: 14283
title: "fix(pptx): line up the transition tiles' icons"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-ribbon-layout.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/ribbon/other-tabs.tsx"
  - "postmortems/2026/2026-12-06-pr14283-line-up-the-transition-tiles-icons.md"
severity: user-facing
source: written
---

# fix(pptx): line up the transition tiles' icons

[#14283](https://github.com/macro-inc/macro/pull/14283).

## Symptom

On the Transitions tab the Random bars tile's icon sat higher than every other tile's, so the gallery row looked ragged.

## Root cause

Each 56px tile centered its icon and name vertically. "Random bars" wraps to two lines in the tile's width, so its content block was taller and its icon moved up.

## Fix

Tiles stack from the top with a fixed top padding, so icons and the first line of every name line up whatever the name's length.

## How it was found

A visual sweep of main's ribbon against PowerPoint.

## Prevention

`pptx-ribbon-layout.browser.e2e.ts` checks that every transition tile's icon has the same top.

## Prior art

None found for gallery tiles.

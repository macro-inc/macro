---
pr: 14291
title: "fix(ui): keep a pressed control's tooltip hidden until the pointer leaves"
date: 2026-12-06
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Tooltip.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-ribbon-layout.browser.e2e.ts"
  - "postmortems/2026/2026-12-06-pr14291-keep-a-pressed-controls-tooltip-hidden.md"
severity: user-facing
source: written
---

# fix(ui): keep a pressed control's tooltip hidden until the pointer leaves

[#14291](https://github.com/macro-inc/macro/pull/14291).

## Symptom

Clicking a button moments after moving onto it opened its tooltip a moment later anyway, over the pane or menu the click had opened (seen on the presentation ribbon's Show Comments and Picture Styles launcher).

## Root cause

Kobalte's tooltip closes an open tooltip on press, but a click that lands before the 400 ms open delay leaves the pending hover open in place, so the tooltip appears after the click while the pointer still rests on the control. The shared `Tooltip` wrapper did not track presses.

## Fix

The shared tooltip trigger notes a pointer press and keeps its tooltip closed until the pointer leaves the control; hovering again shows it.

## How it was found

A visual sweep of the presentation editor.

## Prevention

`pptx-ribbon-layout.browser.e2e.ts` clicks a ribbon button and checks that no tooltip appears until the pointer leaves and returns. Unit tests run with tooltips off, so this lives in a browser suite.

## Prior art

None found for tooltips reopening after a press.

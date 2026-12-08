---
pr: 14101
title: "fix(pptx): one tile per split command in the phone sheet"
date: 2026-12-05
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/README.md"
  - "apps/web/src/features/block-pptx/browser-test/pptx-ribbon-sheet.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/browser-test/sheet-fixture.tsx"
  - "apps/web/src/features/block-pptx/browser-test/sheet.html"
  - "apps/web/src/features/block-pptx/components/ribbon/controls.tsx"
  - "postmortems/2026/2026-12-05-pr14101-one-tile-per-split-command-in-the-phone-sheet.md"
severity: user-facing
source: written
---

# fix(pptx): one tile per split command in the phone sheet

[#14101](https://github.com/macro-inc/macro/pull/14101).

## Symptom

In the phone More and Insert sheets, New slide showed as two tiles: the command, and a second "New slide ▾" tile beside it.

## Root cause

`RibbonSplitButton` drew its sheet form the way it draws its desktop form, as a button followed by its menu trigger. That pair reads as one control in a ribbon row, but in the sheet's grid each became its own tile.

## Fix

In the sheet, a split command is one tile that opens the split's menu. The menu leads with the command itself (`<testId>-default`), then a separator and the choices, as PowerPoint for iPhone and iPad does. Desktop is unchanged.

## How it was found

Phone-sheet review while the phone More and Insert sheets adopted `RibbonSheet` (#14095).

## Prevention

`pptx-ribbon-sheet.browser.e2e.ts` mounts the real sheet and split button at phone size and checks for one tile, the default row first, and both rows running.

## Prior art

- [#14029](https://github.com/macro-inc/macro/pull/14029): introduced `RibbonSheet` and the sheet forms of the ribbon's controls. This PR gives split commands the one sheet form they lacked.

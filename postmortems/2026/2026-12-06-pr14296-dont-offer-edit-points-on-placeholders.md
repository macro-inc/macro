---
pr: 14296
title: "fix(pptx): don't offer Edit Points on placeholders"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-shapes-geometry.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/ribbon/shape-geometry-menus.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-edit-points.ts"
  - "postmortems/2026/2026-12-06-pr14296-dont-offer-edit-points-on-placeholders.md"
severity: user-facing
source: written
---

# fix(pptx): don't offer Edit Points on placeholders

[#14296](https://github.com/macro-inc/macro/pull/14296).

## Symptom

Right-clicking a title or body placeholder, or opening Shape Format ▸ Edit Shape with one selected, offered Edit Points. PowerPoint greys it out for placeholders.

## Root cause

Whether a shape's points could be edited was decided by its kind alone (drawn shapes and text), and placeholders are text shapes. The ribbon also had its own copy of that kind check.

## Fix

`canEditPoints` leaves placeholders out, and the Edit Shape menu's Edit Points row uses it instead of its own check. Change Shape still applies to placeholders, as in PowerPoint.

## How it was found

A visual sweep of main against PowerPoint.

## Prevention

`pptx-shapes-geometry.browser.e2e.ts` checks that a placeholder offers no Edit Points from the context menu or the ribbon, and a drawn shape does.

## Prior art

None found.

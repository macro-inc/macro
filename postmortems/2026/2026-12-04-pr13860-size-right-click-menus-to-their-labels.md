---
pr: 13860
title: "fix(pptx): size right-click menus to their labels"
date: 2026-12-04
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pptx/components/menu.tsx"
  - "apps/web/src/features/block-pptx/components/stage-context-menu.tsx"
  - "apps/web/src/features/block-pptx/components/smartart/smartart-menu.tsx"
  - "apps/web/src/features/block-pptx/components/slide-rail.tsx"
  - "apps/web/src/features/block-pptx/components/master-rail.tsx"
  - "apps/web/src/features/block-pptx/components/edit-points-overlay.tsx"
  - "apps/web/src/features/block-pptx/components/comments-pane.tsx"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-menus.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(pptx): size right-click menus to their labels

[#13860](https://github.com/macro-inc/macro/pull/13860), merged 2026-12-04.

## Symptom

In the presentation editor, the shape menu's Send to back submenu showed "Send to b…" beside its "Ctrl + Shift + [" shortcut.

## Root cause

Every pptx right-click menu and submenu had a fixed width (`w-56` to `w-64`), and the shared menu row truncates its label to keep room for the shortcut, so any label plus shortcut wider than the fixed width was cut off.

## Fix

A pptx menu wrapper (`components/menu.tsx`) sizes every right-click menu and submenu to its widest row (`w-max`), at least 14rem, capped at the screen width. All pptx menus use it.

## How it was found

Reported from a screenshot of the editor.

## Prevention

`pptx-menus.browser.e2e.ts` opens the slide's, each shape kind's and the slide rail's menus with every submenu and fails if any label or shortcut overflows its box. The i18n rule already asks menus for a minimum width with a cap rather than a fixed width.

## Prior art

- [#13219](https://github.com/macro-inc/macro/pull/13219): a menu sized for one layout got rows that didn't fit; widen the menu and truncate only as a last resort.
- [#13185](https://github.com/macro-inc/macro/pull/13185): a menu's width must come from its widest label, not whichever is visible.
- [#8988](https://github.com/macro-inc/macro/pull/8988): fixed row heights plus `truncate` clipped model names in menus and submenus.

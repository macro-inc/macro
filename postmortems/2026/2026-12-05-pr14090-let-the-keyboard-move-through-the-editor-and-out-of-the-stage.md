---
pr: 14090
title: "fix(pptx): let the keyboard move through the editor and out of the stage"
date: 2026-12-05
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pptx/primitives/region-focus.ts"
  - "apps/web/src/features/block-pptx/components/ribbon/ribbon.tsx"
  - "apps/web/src/features/block-pptx/components/slide-rail.tsx"
  - "apps/web/src/features/block-pptx/components/notes-panel.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-keyboard.browser.e2e.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: written
---

# fix(pptx): let the keyboard move through the editor and out of the stage

[#14090](https://github.com/macro-inc/macro/pull/14090), merged 2026-12-05.

## Symptom

A keyboard-only user could not reach the PowerPoint editor's ribbon, rail or stage: Tab from the page selected shapes instead. Once on the stage, they could never leave it. Closing the SmartArt dialog or the slide show lost their place.

## Root cause

The editor's document keydown handler ran the stage's shortcuts for focus on the page body, including "Tab walks through the shapes". The stage's own Tab handler always called `preventDefault`, with no exit at either end. The dialog and show close handlers refocused the stage unconditionally. The hidden text textarea inside the stage had no `tabindex`.

## Fix

The body path no longer handles Tab. The stage releases Tab past its last shape (Shift+Tab before its first). F6 and Shift+F6 cycle regions marked `data-pptx-region`. Close handlers return focus to the editor control focused before the dialog opened, tracked by a `focusin` listener that skips dialogs and menus. The textarea is `tabindex=-1`.

## How it was found

Accessibility audit (MACRO-8095): a scripted 220-step Tab walk never left `body`.

## Prevention

`pptx-keyboard.browser.e2e.ts` covers Tab from the page, leaving the stage both ways, F6 cycling and focus return. All four fail without the fix. The CI axe check that follows adds role and name coverage.

## Prior art

- #13680 (`postmortems/2026/2026-12-04-pr13680-keep-the-keyboard-moving-through-the-event-composer.md`): a custom editor claimed Tab and trapped focus. Release Tab explicitly.
- #11634 (`postmortems/2026/2026-11-20-pr11634-let-tab-move-through-the-composer-s-recipients.md`): consume Tab only when there is something to act on; take auxiliary controls out of the tab order.
- #11752 (`postmortems/2026/2026-11-23-pr11752-move-tab-only-along-the-tabs-at-the-top-of-the.md`): scope Tab handling to its region.
- #13283 and #13735: dialogs without a `Dialog.Trigger` must restore focus to the remembered opener themselves.

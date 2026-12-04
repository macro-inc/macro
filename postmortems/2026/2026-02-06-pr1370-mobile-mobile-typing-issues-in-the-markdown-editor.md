---
pr: 1370
title: "fix[mobile]: mobile typing issues in the Markdown editor"
date: 2026-02-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-md/component/FrontMatterProperties.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/checklist/checklistPlugin.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/index.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/ios-cursor-scroll/index.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/ios-cursor-scroll/iosCursorScrollPlugin.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/restore-focus/restoreFocusPlugin.ts"
severity: user-facing
source: backfilled
---

# fix[mobile]: mobile typing issues in the Markdown editor

[#1370](https://github.com/macro-inc/macro/pull/1370), merged 2026-02-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

**New: iOS cursor scroll-into-view plugin** (`iosCursorScrollPlugin`)
- When the iOS virtual keyboard opens, the cursor may end up hidden behind it. This new plugin detects keyboard appearance and scrolls the editor so the cursor stays visible with comfortable padding above the keyboard. Maintains this padding as the user types or moves their cursor. 

**Fix: Checkbox focus** (`checklistPlugin`)
- Switched event listeners from `mousedown`/`click` to `pointerdown`/`click` with `PointerEvent` types so they fire correctly on touch.
- Fixed a bounds-check bug (`y <= y + ...` → `y <= top + ...`).
- Moved the bounds check and drag-distance guard _outside_ `editor.update()` so unnecessary editor transactions are avoided when the tap isn't on a checkbox.

**Fix: Restore-focus plugin touch timing** (`restoreFocusPlugin`)
- On iOS touch, `focusin` doesn't fire synchronously after `pointerdown` like it does with mouse clicks. Extended the click-flag timeout from 0ms to 500ms for touch events so the plugin correctly distinguishes user-initiated focus from programmatic focus restoration. This fixes the checkbox focus bugs.

**UI: Hide non-essential elements on mobile** (`MarkdownEditor`, `FrontMatterProperties`)
- Hide the word count overlay and the Lexical state debugger on mobile to save screen real estate.
- Default front-matter properties to collapsed on mobile (expanded on desktop).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

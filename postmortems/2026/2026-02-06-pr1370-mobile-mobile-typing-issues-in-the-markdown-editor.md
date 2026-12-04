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
source: enriched
---

# fix[mobile]: mobile typing issues in the Markdown editor

[#1370](https://github.com/macro-inc/macro/pull/1370), merged 2026-02-06.

## Symptom

On iOS the keyboard could obscure the Markdown cursor. Tapping a checklist box could also interfere with editor focus.

## Root cause

`restoreFocusPlugin` cleared its pointer flag before delayed touch focus arrived. `checklistPlugin` used mouse events and compared the pointer's Y coordinate against itself plus padding.

## Fix

`MarkdownEditor` mounts `iosCursorScrollPlugin` to keep the cursor visible above the keyboard. `checklistPlugin` uses pointer events and checks bounds and drag distance before editing. `restoreFocusPlugin` keeps the touch flag set for 500 ms.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#570](https://github.com/macro-inc/macro/pull/570): introduced the shared focus-restoration logic to handle checkbox interactions.

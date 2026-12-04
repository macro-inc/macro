---
pr: 26
title: "fix: fix focus issues in composers and bigchat"
date: 2025-11-10
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/dock/CreateMenu.tsx"
  - "js/app/packages/app/component/rightbar/Rightbar.tsx"
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitContainer.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/app/signal/focus.ts"
  - "js/app/packages/block-channel/component/MarkdownArea.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatMarkdownArea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/popup/popupPlugin.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/shared/utils.ts"
  - "js/app/packages/core/signal/layout/bigChat.ts"
  - "js/app/packages/core/util/createControlledOpenSignal.ts"
severity: user-facing
source: enriched
---

# fix: fix focus issues in composers and bigchat

[#26](https://github.com/macro-inc/macro/pull/26), merged 2025-11-10.

## Symptom

Opening big chat or using the Create menu could leave focus in the wrong place. Returning to a split could lose the previously focused editor or control.

## Root cause

The split focus tracker in `SplitLayout.tsx` focused the panel element without tracking its last focused child. `CreateMenu.tsx` closed the menu after replacing or inserting a split.

## Fix

The split focus tracker records the last focused child per split and restores it when the layout manager requests focus. `Rightbar.tsx` focuses the chat editor when opening and restores the previously focused element or split when closing. The Create menu closes before the split changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

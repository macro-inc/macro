---
pr: 1416
title: "fix: open in same or new split behavior"
date: 2026-02-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/command/Konsole.tsx"
  - "js/app/packages/app/component/command/KonsoleItem.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "js/app/packages/app/component/next-soup/utils.ts"
  - "js/app/packages/app/component/split-layout/layout.ts"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/block-channel/component/Attachment.tsx"
  - "js/app/packages/block-channel/component/AttachmentsModal.tsx"
  - "js/app/packages/block-email/component/AttachmentPill.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/core/component/AI/component/input/Attachment.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "js/app/packages/core/component/References.tsx"
  - "js/app/packages/core/component/UserTooltip.tsx"
severity: user-facing
source: backfilled
---

# fix: open in same or new split behavior

[#1416](https://github.com/macro-inc/macro/pull/1416), merged 2026-02-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR updates the handling of opening blocks in the same or new split.

- Adds a new method to `useSplitLayout` and layout manager called `openWithSplit` that handles calling replace or insert depending on preference or if there is no capacity. This replaces some (not all) the current usage of `replaceOrInsertSplit`, `insertSplit`, and `replaceSplit`
- Adds `canAppendSplit` to layout manager to check whether there is enough space for another split to be added to the layout
- Adds a `shift+enter` hotkey to `useSoupViewHotkeys` to open the focused entity in a new split 
- Updates `References` to open items in a new split
- Updates channel attachments to open in a new split
- Updates the create menu to create the new entity/block in the same split
- Replaces use of `opt` and `altKey` with `shift` and `shiftKey` to reverse the open operation (reverse of replace/new depending on default)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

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
source: enriched
---

# fix: open in same or new split behavior

[#1416](https://github.com/macro-inc/macro/pull/1416), merged 2026-02-09.

## Symptom

The create menu and other entity actions used different rules for replacing the current split or opening a new one.

## Root cause

`Launcher.tsx`, the command menu, and unified-list handlers made separate replace-or-insert decisions.

## Fix

Add `openWithSplit` and `canAppendSplit` to centralize the opening decision and account for available space. Default creation to the current split, prefer new splits for references and channel attachments, and use Shift to reverse the choice. Add Shift+Enter for opening the selected unified-list item in a new split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

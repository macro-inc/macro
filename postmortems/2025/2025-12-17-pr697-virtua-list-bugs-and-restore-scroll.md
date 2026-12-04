---
pr: 697
title: "fix virtua list bugs and restore scroll"
date: 2025-12-17
area: "unknown"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/app/component/SuspenseContext.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/block-canvas/component/FileSelector.tsx"
  - "js/app/packages/block-canvas/component/MediaSelector.tsx"
  - "js/app/packages/block-channel/component/AttachMenu.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/block-channel/component/ParticipantManager.tsx"
  - "js/app/packages/block-email/component/AttachMenu.tsx"
  - "js/app/packages/core/component/AI/component/input/ChatAttachMenu.tsx"
  - "js/app/packages/core/component/AI/component/tool/ListDocuments.tsx"
  - "js/app/packages/core/component/AI/component/tool/ListEmails.tsx"
  - "js/app/packages/core/component/AI/component/tool/UnifiedSearch.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/EmojiMenu.tsx"
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
  - "js/app/patches/virtua%400.48.1.patch"
severity: user-facing
source: enriched
---

# fix virtua list bugs and restore scroll

[#697](https://github.com/macro-inc/macro/pull/697), merged 2025-12-17.

## Symptom

The unified list could go blank after opening another panel or navigating back to the list. Returning to it also lost the scroll position.

## Root cause

A Suspense boundary could suspend the unified list without exposing that state to the virtual list's scroll handling.

## Fix

Add `SuspenseContextComp` in `SuspenseContext.tsx` and use its pending state to restore virtual list scroll. Restore the scroll position on navigation back to the unified list. Upgrade `virtua` and migrate callers to offset-based item lookup and pixel-based buffering.

## How it was found

The PR body identifies opening a panel and navigating back as triggers for the blank list.

## Prevention

`Root.tsx` warns when the root Suspense fallback runs after the initial render.

## Prior art

None found.

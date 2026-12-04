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
source: backfilled
---

# fix virtua list bugs and restore scroll

[#697](https://github.com/macro-inc/macro/pull/697), merged 2025-12-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fix virtua "blank" list in unified-list, when adding new panels or navigating back to list.
  - Issue is caused by Suspense triggering, so only Suspense components that render UnifiedList are replace with `<SuspenseContextComp/>`. SuspenseContextComp is a Suspense with context that exposes when suspense is pending, so watching on pending, virtua can restore scroll. 
- Restore scroll when navigating back to unified-list view.
- Update virtua to 0.48.1 which causes breaking changes
- Added Root Suspense fallback warning log
  - Root Suspense after initial render should never be triggered, but currently some resources trigger it, one of them is opening new split panel.

```js
// before
handle.findStartIndex();
// after
handle.findItemIndex(handle.scrollOffset);

// before
handle.findEndIndex();
// after
handle.findItemIndex(handle.scrollOffset + handle.viewportSize);

//before
overscan={ITEM_COUNT}
//after
bufferSize={ITEM_COUNT * ITEM_SIZE)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

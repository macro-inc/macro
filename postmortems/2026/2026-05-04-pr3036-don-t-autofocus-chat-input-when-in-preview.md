---
pr: 3036
title: "fix(chat): don't autofocus chat input when in preview"
date: 2026-05-04
area: "chat"
crates: []
paths:
  - "js/app/packages/block-chat/component/Chat.tsx"
severity: user-facing
source: enriched
---

# fix(chat): don't autofocus chat input when in preview

[#3036](https://github.com/macro-inc/macro/pull/3036), merged 2026-05-04.

## Symptom

Opening a chat preview while typing in search could move the search caret to the start.

## Root cause

`ChatInner` autofocused its composer on mount. The preview panel then refocused the search bar, collapsing its contenteditable selection.

## Fix

`block-chat/component/Chat.tsx` uses `useMaybePreviewPanel()` to disable composer autofocus inside previews. Full chat blocks retain autofocus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2420](https://github.com/macro-inc/macro/pull/2420): applied the same preview autofocus guard to channels.

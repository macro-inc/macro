---
pr: 3462
title: "fix(md): update mobile mentions menu to always show 2 users if available"
date: 2026-05-21
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/configured-discussion-markdown-editor.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.ts"
severity: user-facing
source: enriched
---

# fix(md): update mobile mentions menu to always show 2 users if available

[#3462](https://github.com/macro-inc/macro/pull/3462), merged 2026-05-21.

## Symptom

In the mobile mentions menu, documents and channels could rank above the first two user suggestions.

## Root cause

`sortMobileMentions` ranked all item types together without reserving positions for user candidates. The discussion Markdown editor also configured its mentions as a channel editor.

## Fix

`MentionsMenu.tsx` passes user candidates to `sortMobileMentions`, which pins up to two at the top and removes duplicates from the remaining results. `configured-discussion-markdown-editor.ts` drops the channel configuration.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts` adds tests for pinning, deduplication, and lists with fewer than two candidates.

## Prior art

- [#3158](https://github.com/macro-inc/macro/pull/3158): addressed user and group ordering in the same mobile menu.

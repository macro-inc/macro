---
pr: 661
title: "fix(md): fix single line util for single item lists"
date: 2025-12-16
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: enriched
---

# fix(md): fix single line util for single item lists

[#661](https://github.com/macro-inc/macro/pull/661), merged 2025-12-16.

## Symptom

The markdown single-line utility extracted the wrong content for a list with one item.

## Root cause

`$singleLineNode` in `LexicalMarkdown/utils.ts` passed the outer list node to `takeInlineUntilLineBreak` in the single-item branch.

## Fix

Pass the list item itself to `takeInlineUntilLineBreak`. This extracts inline content up to the first line break from the item's children.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#640](https://github.com/macro-inc/macro/pull/640): introduced the Lexical-based single-line markdown conversion.

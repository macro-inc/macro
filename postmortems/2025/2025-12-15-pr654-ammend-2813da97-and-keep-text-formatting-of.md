---
pr: 654
title: "fix(md): ammend [2813da97] and keep text formatting of children"
date: 2025-12-15
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: enriched
---

# fix(md): ammend [2813da97] and keep text formatting of children

[#654](https://github.com/macro-inc/macro/pull/654), merged 2025-12-15.

## Symptom

Single-line Markdown previews lost inline formatting.

## Root cause

`$singleLineNode` in `LexicalMarkdown/utils.ts` extracted plain text from paragraphs and list items and replaced their children with new text nodes.

## Fix

Add `takeInlineUntilLineBreak` to collect existing nodes until a line break, skipping whitespace-only text. Append those nodes in the paragraph and list-item branches so they can retain their formatting.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#640](https://github.com/macro-inc/macro/pull/640): Introduced the Lexical-based single-line Markdown conversion.

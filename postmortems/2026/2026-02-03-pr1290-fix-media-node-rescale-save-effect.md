---
pr: 1290
title: "fix(md): fix media node rescale save effect"
date: 2026-02-03
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
severity: user-facing
source: enriched
---

# fix(md): fix media node rescale save effect

[#1290](https://github.com/macro-inc/macro/pull/1290), merged 2026-02-03.

## Symptom

Image and video resize changes could fail to persist in Markdown documents.

## Root cause

The effects in `MarkdownImage.tsx` and `MarkdownVideo.tsx` read `debouncedScale` inside the Lexical editor update callback.

## Fix

Declare `debouncedScale` as the Solid effect dependency via `on` in both decorators. Pass the captured value to `node.setScale` inside the editor transaction.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

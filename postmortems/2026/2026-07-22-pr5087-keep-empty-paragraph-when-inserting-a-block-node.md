---
pr: 5087
title: "fix(editor): keep empty paragraph when inserting a block node into an empty doc"
date: 2026-07-22
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: enriched
---

# fix(editor): keep empty paragraph when inserting a block node into an empty doc

[#5087](https://github.com/macro-inc/macro/pull/5087), merged 2026-07-22.

## Symptom

Pasting an image or inserting another block into an empty markdown document could leave nowhere to place the caret.

## Root cause

`$insertNodesAndSplitList` used normal insertion, which could remove the editor's only empty paragraph when the inserted nodes could not merge with it.

## Fix

Detect an anchor at the start of the only empty top-level element in `LexicalMarkdown/utils.ts`. Splice the new nodes before that element so it remains available for typing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

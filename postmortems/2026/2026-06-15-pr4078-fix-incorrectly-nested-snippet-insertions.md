---
pr: 4078
title: "fix(md): fix incorrectly nested snippet insertions"
date: 2026-06-15
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/SnippetsMenu/SnippetsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/snippets/snippetInsertion.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/snippets/snippetsPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): fix incorrectly nested snippet insertions

[#4078](https://github.com/macro-inc/macro/pull/4078), merged 2026-06-15.

## Symptom

Inserted Markdown snippets could contain text that could not be edited or deleted.

## Root cause

The snippet plugin replaced an inline await node with block-level nodes, nesting paragraphs inside a paragraph.

## Fix

`$replaceAwaitNodeWithSnippet` in `snippetInsertion.ts` replaces a lone placeholder's paragraph, unwraps a single inline paragraph, or inserts multi-block content at the root. `SnippetsMenu.tsx` now supplies the fetch callback for the insertion command.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3967](https://github.com/macro-inc/macro/pull/3967): addressed snippet parsing through the same editor plugin.

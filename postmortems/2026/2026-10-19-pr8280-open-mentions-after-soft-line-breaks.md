---
pr: 8280
title: "fix(markdown): open mentions after soft line breaks"
date: 2026-10-19
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/nodes/InlineSearchNode.ts"
severity: user-facing
source: enriched
---

# fix(markdown): open mentions after soft line breaks

[#8280](https://github.com/macro-inc/macro/pull/8280), merged 2026-10-19.

## Symptom

Typing the mention trigger immediately after a soft line break in markdown inserted
plain text without opening the menu.

## Root cause

Lexical used an element caret between paragraph children, but the shared trigger check
interpreted the child index as a character offset in the preceding text.

## Fix

`packages/lexical-core/nodes/InlineSearchNode.ts` reads neighboring text for element
carets at child boundaries. A mention after Shift+Enter opens and filters the menu while
an embedded mid-word trigger remains literal.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts` tests
soft-break triggers on hardware and software keyboard paths and preservation of
following text.

## Prior art

- [#6790](https://github.com/macro-inc/macro/pull/6790): Also changes mention trigger behavior beside existing text.

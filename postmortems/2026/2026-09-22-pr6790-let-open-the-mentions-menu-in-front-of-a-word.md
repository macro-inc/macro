---
pr: 6790
title: "fix(editor): let @ open the mentions menu in front of a word"
date: 2026-09-22
area: "editor"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts"
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/lexical-core/nodes/InlineSearchNode.ts"
severity: user-facing
source: enriched
---

# fix(editor): let @ open the mentions menu in front of a word

[#6790](https://github.com/macro-inc/macro/pull/6790), merged 2026-09-22.

## Symptom

Typing `@` immediately before an existing word did not open the mention picker.

## Root cause

`mentionsPlugin.ts` passed an after-caret regex to `validTriggerPosition`, and the before-caret check did not examine an adjacent text node across a formatting boundary.

## Fix

The mentions plugin opts out of after-caret constraints. `InlineSearchNode.ts` checks the previous text sibling at offset zero so an `@` typed inside a formatted word still stays literal.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts` covers word start, mid-word, formatting boundaries, whitespace, empty paragraphs, and the insert flow.

## Prior art

None found.

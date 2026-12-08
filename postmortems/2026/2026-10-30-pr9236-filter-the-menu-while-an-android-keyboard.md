---
pr: 9236
title: "fix(mentions): filter the @ menu while an Android keyboard composes a word"
date: 2026-10-30
area: "mentions"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts"
  - "packages/lexical-core/nodes/InlineSearchNode.ts"
severity: user-facing
source: enriched
---

# fix(mentions): filter the @ menu while an Android keyboard composes a word

[#9236](https://github.com/macro-inc/macro/pull/9236), merged 2026-10-30.

## Symptom

On Android, the mention menu could show no matches until the software keyboard committed
the word.

## Root cause

Lexical kept a zero-width composition placeholder in the inline search node. The query
included it with the typed letters.

## Fix

`packages/lexical-core/nodes/InlineSearchNode.ts` strips the composition placeholder in
`inlineSearchTerm` before extracting the query. Shared inline menus can filter while the
keyboard is still composing.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts` inserts
composing text and checks that the mention menu filters before commit.

## Prior art

None found.

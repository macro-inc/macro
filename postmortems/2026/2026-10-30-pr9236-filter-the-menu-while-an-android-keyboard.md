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
source: backfilled
---

# fix(mentions): filter the @ menu while an Android keyboard composes a word

[#9236](https://github.com/macro-inc/macro/pull/9236), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

On Android, typing `@` and then a name or document title showed no
matches. The menu only started filtering once the word was finished, if
at all.

Keyboards that compose words, such as Samsung Keyboard, SwiftKey and
Gboard in its composing mode, send each word as a composition. While a
word is composing, Lexical keeps a zero-width space (U+200B) in the
text node and removes it only when the word is committed. After an `@`,
that node is the inline search node, so the menu searched for
`​` plus the typed letters, which matched nothing.

Macro task: MACRO-4399

## Fix

- `packages/lexical-core/nodes/InlineSearchNode.ts`: derive the search
  term through `inlineSearchTerm`, which drops the composition
  placeholder before trimming and stripping the trigger. Every inline
  menu (`@`, `:`, `/`, `;`, `#`) shares this path.
- `mentionTrigger.test.ts`: cover a software keyboard composing the
  word after `@`. The test fails without the fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts`

## Prior art

_not recorded_

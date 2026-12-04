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
source: backfilled
---

# fix(markdown): open mentions after soft line breaks

[#8280](https://github.com/macro-inc/macro/pull/8280), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Typing a word, Shift+Enter, then `@` in markdown leaves `@` as plain text instead of opening mention search. Lexical places the caret between paragraph children after a soft break, but the trigger check treated that child index as a character offset into the preceding word.

## Fix

- Read text before and after element carets using child boundaries, so `@` opens and filters immediately after soft breaks while mid-word triggers stay literal.
- Add regression coverage for hardware and software keyboard input, following-word preservation, and the other shared inline menus; document the interaction in the editor agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts`

## Prior art

_not recorded_

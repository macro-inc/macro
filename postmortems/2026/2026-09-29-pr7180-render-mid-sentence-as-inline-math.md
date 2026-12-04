---
pr: 7180
title: "fix(md): render mid-sentence $$\u2026$$ as inline math"
date: 2026-09-29
area: "md"
crates:
  - "lexical-core"
paths:
  - "packages/lexical-core/tests/katex.test.ts"
  - "packages/lexical-core/transformers/katex.ts"
severity: user-facing
source: backfilled
---

# fix(md): render mid-sentence $$…$$ as inline math

[#7180](https://github.com/macro-inc/macro/pull/7180), merged 2026-09-29.

## Symptom

Inline math in agent sessions rendered a full line above the surrounding prose (reported in the channel with a screenshot of a Namespace invoice review).

The agent's reply wrapped amounts in double dollars mid-sentence, e.g. `includes $$750{,}000$$ unit-minutes`. `E_BLOCK_EQUATION_NODE` matches any `$$…$$` and creates a display-mode equation node, so KaTeX rendered `.katex-display` (a centred block with `margin: 1em 0`) inside the inline-block sitting in the middle of a text line. The inline-block grew to two lines tall with the equation at the top, which is exactly the misalignment in the screenshot. Single-dollar `$…$` math was never affected.

## Root cause

_not recorded_

## Fix

`$$…$$` is now display math only when nothing but whitespace shares its line (scanning siblings up to the nearest line break, after `@lexical/markdown` has split the match into its own text node). Otherwise the transformer creates an inline equation node. Standalone `$$…$$` lines and multi-line `$$` blocks are unchanged.

This lives in `packages/lexical-core`, so it applies to agent sessions, AI chat, channel messages and the markdown editor alike.

## How it was found

_not recorded_

## Prevention

- Added cases to `packages/lexical-core/tests/katex.test.ts` (embedded, multiple on one line, trailing punctuation, whitespace-only surroundings stays display). Full `lexical-core` suite: 266 passed.
- `just check` passes.
- Reproduced in the browser with a temporary agent-ui gallery fixture using the exact markdown from the reported session (fixture removed before commit), then re-rendered after the fix.

Before:

[Before: $$ amounts float a line above the text](https://cursor.com/agents/bc-9ae890dd-8831-4e64-80d9-3d2d0753c67a/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Finline-math-before.png)

After:

[After: $$ amounts sit on the text baseline; standalone $$ lines remain display math](https://cursor.com/agents/bc-9ae890dd-8831-4e64-80d9-3d2d0753c67a/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Finline-math-after.png)

## Prior art

_not recorded_

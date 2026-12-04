---
pr: 5988
title: "fix(agent): render dollar-delimited math correctly"
date: 2026-09-03
area: "agent"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/TextPart.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "packages/lexical-core/tests/katex.test.ts"
  - "packages/lexical-core/transformers/katex.ts"
severity: user-facing
source: backfilled
---

# fix(agent): render dollar-delimited math correctly

[#5988](https://github.com/macro-inc/macro/pull/5988), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- preserve the existing `$...$` and `$$...$$` math syntax
- import single-line and multiline `$$` equations as display math instead of forcing them inline
- make static markdown honor each equation node's inline/display flag
- give agent transcript math the existing horizontal-overflow container
- add focused tests for inline `$`, single-line `$$`, and multiline `$$`

## How it was found

_not recorded_

## Prevention

- `bunx vitest run --project lexical-core ../../packages/lexical-core/tests/katex.test.ts` — 3 passed
- focused Biome check — passed
- `bun run type-check` — passed
- CI — 22 successful, 0 failed, 0 pending

## Prior art

_not recorded_

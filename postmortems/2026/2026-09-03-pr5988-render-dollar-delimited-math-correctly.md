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
source: enriched
---

# fix(agent): render dollar-delimited math correctly

[#5988](https://github.com/macro-inc/macro/pull/5988), merged 2026-09-03.

## Symptom

Double-dollar equations rendered inline in static Markdown, and display math in agent transcripts could overflow its container.

## Root cause

`transformers/katex.ts` created inline equation nodes for double-dollar input, and `StaticMarkdown.tsx` forced inline rendering regardless of the node flag.

## Fix

The transformer creates display equation nodes for double-dollar input and the static renderer follows each node's inline flag. `TextPart.tsx` uses the existing math overflow container.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/katex.test.ts` checks inline dollar math and single-line and multiline double-dollar math.

## Prior art

None found.

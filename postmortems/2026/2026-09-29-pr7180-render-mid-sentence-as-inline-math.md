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
source: enriched
---

# fix(md): render mid-sentence $$…$$ as inline math

[#7180](https://github.com/macro-inc/macro/pull/7180), merged 2026-09-29.

## Symptom

Double-dollar math embedded in an agent sentence could rise above and misalign the surrounding text.

## Root cause

The transformer in `katex.ts` treated any double-dollar expression as display math, even between prose fragments.

## Fix

The transformer checks the surrounding line before choosing display mode. Double-dollar math in prose stays inline, while standalone equations still render as display math.

## How it was found

A screenshot in a user report showed the formula on a separate visual line above the surrounding sentence.

## Prevention

`packages/lexical-core/tests/katex.test.ts` adds inline and standalone double-dollar cases.

## Prior art

- [#5988](https://github.com/macro-inc/macro/pull/5988): enabled display rendering for double-dollar equations.

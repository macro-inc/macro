---
pr: 2571
title: "fix(md): align our latex regex with gfm whitespace rules"
date: 2026-04-14
area: "md"
crates: []
paths:
  - "js/app/packages/lexical-core/transformers/katex.ts"
severity: user-facing
source: enriched
---

# fix(md): align our latex regex with gfm whitespace rules

[#2571](https://github.com/macro-inc/macro/pull/2571), merged 2026-04-14.

## Symptom

The Markdown editor could interpret text as inline math when the inner side of a dollar delimiter touched whitespace.

## Root cause

Both regexes on `E_INLINE_EQUATION_NODE` in `transformers/katex.ts` accepted whitespace immediately inside the delimiters.

## Fix

Add a negative whitespace lookahead after the opening dollar and a negative whitespace lookbehind before the closing dollar. Apply the same rule to typing and Markdown imports.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

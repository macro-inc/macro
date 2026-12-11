---
pr: 939
title: "fix(lexical-core): keep numbers longer than 9 digits out of list markers"
date: 2026-12-11
area: "lexical-core"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/styles.css"
  - "packages/lexical-core/tests/list-transformers.test.ts"
  - "packages/lexical-core/transformers/customTransformers.ts"
severity: user-facing
source: written
---

# fix(lexical-core): keep numbers longer than 9 digits out of list markers

[#939](https://github.com/macro-inc/macro-internal/pull/939).

## Symptom

A channel message starting with a long number and `. text` (a 15-digit account
id) rendered as a numbered list whose marker, `2147483647.`, wrapped two digits
per line down over the following messages.

## Root cause

Our ordered-list markdown transformer reused Lexical's `ORDERED_LIST` regex,
`^(\s*)(\d{1,})\.\s`, with no digit cap (CommonMark allows at most 9), and
`ORDERED_LIST_ENTER` did the same. The browser clamps `<ol start>` to
2147483647, and the static renderer's fixed 1.5rem number column let that
marker wrap.

## Fix

Both transformers now match 1 to 9 digits, so longer numbers stay paragraph
text; stored messages are re-rendered from markdown, so old ones are fixed too.
The static number ends at the item's left edge on one line and grows leftwards
instead of wrapping.

## How it was found

User report with screenshots; the stacked digits read as INT32_MAX.

## Prevention

Tests in `packages/lexical-core/tests/list-transformers.test.ts` import a
15-digit line as a paragraph and keep 1- and 9-digit markers as lists.

## Prior art

[#9253](https://github.com/macro-inc/macro/pull/9253) (keep typed start numbers
on ordered lists) added the custom ordered-list transformer this fix caps; no
earlier marker-length fix found.

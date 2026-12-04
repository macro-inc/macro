---
pr: 4255
title: "fix(md): no fetch for golden bytes"
date: 2026-06-22
area: "md"
crates: []
paths:
  - "js/lexical-core/markdown-golden.ts"
severity: user-facing
source: enriched
---

# fix(md): no fetch for golden bytes

[#4255](https://github.com/macro-inc/macro/pull/4255), merged 2026-06-22.

## Symptom

Loading the Markdown golden bytes depended on a fetch that could fail with an HTTP error.

## Root cause

`getMarkdownGoldenBytes` in `js/lexical-core/markdown-golden.ts` obtained the fixture from a URL and returned the cached byte array directly.

## Fix

Dynamically import the bundled `MARKDOWN_GOLDEN` bytes and cache that load. Return a copy to each caller using `slice()`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

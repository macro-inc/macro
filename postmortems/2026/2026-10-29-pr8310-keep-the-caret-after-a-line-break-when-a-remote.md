---
pr: 8310
title: "fix(collab): keep the caret after a line break when a remote edit lands"
date: 2026-10-29
area: "collab"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/cursor.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/undo.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts"
  - "packages/lexical-core/constants.ts"
severity: user-facing
source: enriched
---

# fix(collab): keep the caret after a line break when a remote edit lands

[#8310](https://github.com/macro-inc/macro/pull/8310), merged 2026-10-29.

## Symptom

A remote edit could move a local caret from the line after a break to the start of the Markdown block.

## Root cause

In `collaboration/cursor.ts`, element-point encoding used the node's position in its parent and decoding forced the child offset to zero.

## Fix

Encode element points in the element's own child list and decode the clamped offset. Keep the existing zero-offset fallback for older cursor shapes.

## How it was found

A collaboration fuzzer found the problem, and a two-peer browser regression reproduced it after remote changes.

## Prevention

`fuzz/regressions.browser.e2e.ts` covers caret restoration after paragraph and code-block line breaks.

## Prior art

- [#8309](https://github.com/macro-inc/macro/pull/8309): Added the fuzzer and harness that exposed the caret regression.

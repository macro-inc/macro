---
pr: 4501
title: "fix(md): mention parsing - use fallback on missing fields"
date: 2026-07-06
area: "md"
crates: []
paths:
  - "js/lexical-core/nodes/ClassedBlockNode.ts"
  - "js/lexical-core/tests/internal-transformer-fallbacks.test.ts"
  - "js/lexical-core/transformers/await.ts"
  - "js/lexical-core/transformers/classedBlock.ts"
  - "js/lexical-core/transformers/image.ts"
  - "js/lexical-core/transformers/katex.ts"
  - "js/lexical-core/transformers/mentions.ts"
  - "js/lexical-core/transformers/paste.ts"
  - "js/lexical-core/transformers/snapshot.ts"
  - "js/lexical-core/transformers/transformers.ts"
  - "js/lexical-core/transformers/unknownFallback.ts"
  - "js/lexical-core/transformers/video.ts"
  - "js/lexical-core/transformers/watermark.ts"
severity: user-facing
source: enriched
---

# fix(md): mention parsing - use fallback on missing fields

[#4501](https://github.com/macro-inc/macro/pull/4501), merged 2026-07-06.

## Symptom

Malformed Markdown mentions and other internal nodes could fail to produce a usable rendered node.

## Root cause

Several internal transformers logged parse errors or returned early without a replacement. The email quote transformer also lacked complete metadata validation.

## Fix

Add shared unknown-mention fallbacks in `js/lexical-core/transformers/unknownFallback.ts` and use them for malformed internal elements and text matches. Validate email quote tag names and class metadata before building a node.

## How it was found

_not recorded_

## Prevention

`js/lexical-core/tests/internal-transformer-fallbacks.test.ts` exercises malformed internal markup and the fallback rendering.

## Prior art

None found.

---
pr: 5962
title: "fix(lexical): gate importDOM claims"
date: 2026-08-26
area: "lexical"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/block-email/util/appendedReplyRoundTrip.test.ts"
  - "packages/lexical-core/nodes/DocumentCardNode.ts"
  - "packages/lexical-core/nodes/HtmlRenderNode.ts"
  - "packages/lexical-core/nodes/ImageNode.ts"
  - "packages/lexical-core/nodes/PasteNode.ts"
  - "packages/lexical-core/nodes/UnknownMentionNode.ts"
  - "packages/lexical-core/nodes/VideoNode.ts"
  - "packages/lexical-core/tests/mediaWrapperImport.test.ts"
severity: user-facing
source: backfilled
---

# fix(lexical): gate importDOM claims

[#5962](https://github.com/macro-inc/macro/pull/5962), merged 2026-08-26.

## Symptom

Lexical's HTML importer picks a **single claimant per element** (ties go to the first-registered node) and **never falls back** when that claimant's conversion returns `null`. Several of our nodes claimed every `<div>` unconditionally and only checked their identifying marker inside the conversion function — so they swallowed every other node's divs: the element lost its conversion entirely and its structure was flattened on import.

Most visible symptom (how this was found): reopening an email reply draft with the quoted thread appended lost the quote wrapper's `ClassedBlockNode` identity, so **"Hide quoted text" no-opped** after a draft save/reload, and the next send appended a **duplicate quote**.

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/util/appendedReplyRoundTrip.test.ts`
- `packages/lexical-core/tests/mediaWrapperImport.test.ts`

## Prior art

_not recorded_

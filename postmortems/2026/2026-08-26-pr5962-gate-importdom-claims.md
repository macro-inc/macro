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
source: enriched
---

# fix(lexical): gate importDOM claims

[#5962](https://github.com/macro-inc/macro/pull/5962), merged 2026-08-26.

## Symptom

Reopening an email reply draft broke Hide quoted text. Sending the reply could append a second copy of the quote.

## Root cause

Several Lexical nodes claimed unrelated divs before checking their markers. The importer selected one claimant and did not fall back when its conversion returned null.

## Fix

Move the marker checks into the div claim callbacks of the paste, HTML, document card, and unknown mention nodes. Require a direct, single media child for image and video wrapper claims so ancestor containers keep their intended node type.

## How it was found

The issue was observed when saving and reopening an email reply draft containing a quote.

## Prevention

`apps/web/src/features/block-email/util/appendedReplyRoundTrip.test.ts` checks quoted-reply HTML export and import. `packages/lexical-core/tests/mediaWrapperImport.test.ts` checks media wrapper imports.

## Prior art

None found.

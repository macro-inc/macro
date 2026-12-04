---
pr: 4458
title: "fix(md): fix mention->card node split, fix list number merge"
date: 2026-07-02
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx"
  - "js/app/packages/theme/components/ThemeChips.tsx"
  - "js/lexical-core/nodes/DocumentCardNode.ts"
  - "js/lexical-core/tests/document-card-conversion.test.ts"
  - "js/lexical-core/tests/list-transformers.test.ts"
  - "js/lexical-core/transformers/customTransformers.ts"
severity: user-facing
source: enriched
---

# fix(md): fix mention->card node split, fix list number merge

[#4458](https://github.com/macro-inc/macro/pull/4458), merged 2026-07-02.

## Symptom

Converting a mention into a card could split the surrounding Markdown content incorrectly.

## Root cause

The conversion in `DocumentCardNode.ts` manually located the top-level block around the mention.

## Fix

Use Lexical's `$splitNode` in `js/lexical-core/nodes/DocumentCardNode.ts` and remove empty ancestor elements after inserting the card. The patch also adjusts the custom Markdown transformers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

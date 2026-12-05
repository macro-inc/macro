---
pr: 7526
title: "fix(md): flx mention flashing"
date: 2026-10-05
area: "md"
crates:
  - "lexical-core"
paths:
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/lexical-core/nodes/DocumentCardNode.ts"
  - "packages/lexical-core/nodes/DocumentMentionNode.ts"
  - "packages/lexical-core/tests/document-reference-decorator-stability.test.ts"
severity: user-facing
source: enriched
---

# fix(md): flx mention flashing

[#7526](https://github.com/macro-inc/macro/pull/7526), merged 2026-10-05.

## Symptom

Document mentions and cards could flash or restart their preview query after editing a direct sibling.

## Root cause

The Lexical document reference nodes could return a new decorator component for the same reference when redecorated.

## Fix

In `DocumentCardNode.ts` and `DocumentMentionNode.ts`, the node caches the decorator by signature. Re-decoration with the same signature reuses the existing component.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/document-reference-decorator-stability.test.ts` checks document reference decorators stay stable across sibling edits.

## Prior art

None found.

---
pr: 1235
title: "fix(md): wrap document card in suspense for queries"
date: 2026-01-29
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
severity: user-facing
source: enriched
---

# fix(md): wrap document card in suspense for queries

[#1235](https://github.com/macro-inc/macro/pull/1235), merged 2026-01-29.

## Symptom

_not recorded_

## Root cause

The document card's preview queries were read by eager memos without a card-local
Suspense boundary.

## Fix

`js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx`
renders `DocumentCardInner` under `Suspense`. Preview data and previewability are now
read through accessors under the boundary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

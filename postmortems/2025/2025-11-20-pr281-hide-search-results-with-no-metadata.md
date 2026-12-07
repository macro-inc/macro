---
pr: 281
title: "fix: hide search results with no metadata"
date: 2025-11-20
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/command/useChatItems.ts"
  - "js/app/packages/app/component/command/useDocumentItems.ts"
  - "js/app/packages/app/component/command/useSearchItems.ts"
  - "js/app/packages/macro-entity/src/queries/search.ts"
severity: user-facing
source: enriched
---

# fix: hide search results with no metadata

[#281](https://github.com/macro-inc/macro/pull/281), merged 2025-11-20.

## Symptom

Search showed hard-deleted documents whose entries were still in the search index.

## Root cause

The command item builders and `useMapSearchResponseItem` tested `metadata?.deleted_at`. Hard-deleted index hits had null metadata, so that check let them through.

## Fix

 `useChatItems.ts`, `useDocumentItems.ts`, `useSearchItems.ts`, and the entity mapper in `queries/search.ts` now skip results with missing metadata. They also continue to skip results with a deletion timestamp.

## How it was found

The PR body recorded a document search response containing a hard-deleted hit with null metadata.

## Prevention

No new regression test added.

## Prior art

None found.

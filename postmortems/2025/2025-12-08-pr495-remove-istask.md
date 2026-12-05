---
pr: 495
title: "fix: remove isTask"
date: 2025-12-08
area: "repo"
crates: []
paths:
  - "js/app/packages/block-chat/definition.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/basicDocument.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/basicDocumentSubType.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentMetadata.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentMetadataSubType.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentPreviewData.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentPreviewDataSubType.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentResponseMetadata.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentResponseMetadataSubType.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/documentSubType.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/soupDocument.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/soupDocumentSubType.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
severity: user-facing
source: enriched
---

# fix: remove isTask

[#495](https://github.com/macro-inc/macro/pull/495), merged 2025-12-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The chat block's `DocumentMetadata` object in `js/app/packages/block-chat/definition.ts`
drops `isTask: false`. The storage client schema changes include new generated document
subtype definitions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

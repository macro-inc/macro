---
pr: 459
title: "fix [properties-frontend] - type check fixes"
date: 2025-12-05
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-chat/definition.ts"
  - "js/app/packages/core/component/Properties/types.ts"
  - "js/app/packages/service-properties/generated/schemas/entityType.ts"
  - "js/app/packages/service-properties/generated/zod.ts"
  - "js/app/packages/service-properties/openapi.json"
  - "js/app/packages/service-properties/service.ts"
  - "js/app/packages/service-storage/generated/schemas/basicDocument.ts"
  - "js/app/packages/service-storage/generated/schemas/createDocumentRequest.ts"
  - "js/app/packages/service-storage/generated/schemas/documentMetadata.ts"
  - "js/app/packages/service-storage/generated/schemas/documentPreviewData.ts"
  - "js/app/packages/service-storage/generated/schemas/documentResponseMetadata.ts"
  - "js/app/packages/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-storage/generated/schemas/soupDocument.ts"
  - "js/app/packages/service-storage/generated/schemas/soupEmailThreadPreviewMetadata.ts"
  - "js/app/packages/service-storage/generated/schemas/soupEnrichedEmailThreadPreviewAllOf.ts"
  - "js/app/packages/service-storage/generated/schemas/soupLabel.ts"
  - "js/app/packages/service-storage/generated/schemas/soupLabelListVisibility.ts"
  - "js/app/packages/service-storage/generated/schemas/soupLabelType.ts"
  - "js/app/packages/service-storage/generated/schemas/soupMessageListVisibility.ts"
  - "js/app/packages/service-storage/generated/zod.ts"
  - "js/app/packages/service-storage/openapi.json"
severity: user-facing
source: enriched
---

# fix [properties-frontend] - type check fixes

[#459](https://github.com/macro-inc/macro/pull/459), merged 2025-12-05.

## Symptom

The frontend properties code failed type checking.

## Root cause

The chat block omitted `isTask`, and the properties code duplicated entity types and request schemas locally.

## Fix

The chat definition supplies `isTask: false`. `PropertyDefinitionFlat` uses `EntityType`, and `service-properties/service.ts` reuses generated request schemas for the properties endpoints.

## How it was found

The PR body identifies frontend type-check failures.

## Prevention

No new regression test added.

## Prior art

None found.

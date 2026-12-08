---
pr: 573
title: "fix (types): deleted at must be included in project schema :("
date: 2025-12-11
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-project/definition.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/basicDocument.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/chat.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/postSoupRequest.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/postSoupRequestAllOf.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/project.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/projectDeletedAt.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
  - "js/app/packages/service-clients/service-storage/projects.ts"
severity: user-facing
source: enriched
---

# fix (types): deleted at must be included in project schema :(

[#573](https://github.com/macro-inc/macro/pull/573), merged 2025-12-11.

## Symptom

_not recorded_

## Root cause

Project objects created in `block-project/definition.ts` and `service-storage/projects.ts` omitted the `deletedAt` field required by the project schema.

## Fix

Regenerate the storage client schemas and set `deletedAt: null` in the project definition and `useCreateProject`. The locally constructed project objects now include the required nullable field.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

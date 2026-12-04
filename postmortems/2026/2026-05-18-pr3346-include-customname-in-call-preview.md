---
pr: 3346
title: "fix(calls): include customName in call preview"
date: 2026-05-18
area: "calls"
crates: []
paths:
  - "js/app/packages/queries/preview/fetchers.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/callRecordPreviewData.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/callRecordPreviewDataCustomName.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
  - "rust/cloud-storage/.sqlx/query-c449c7237e08cf511f7bc2182d62e12e2aaff653c37f79cd3feb22ea4b849ea6.json"
  - "rust/cloud-storage/call/src/domain/models.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo.rs"
severity: user-facing
source: enriched
---

# fix(calls): include customName in call preview

[#3346](https://github.com/macro-inc/macro/pull/3346), merged 2026-05-18.

## Symptom

Call mentions displayed the channel name even when the recorded call had a custom title.

## Root cause

`CallRecordPreviewData` and the batch preview query omitted `custom_name`, so `fetchCallPreviews` could only use `channelName`.

## Fix

Add `custom_name` to the preview response and select it for recordings, with null for active calls. Prefer `customName` in `fetchers.ts` and update the generated preview schema and SQLx metadata.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

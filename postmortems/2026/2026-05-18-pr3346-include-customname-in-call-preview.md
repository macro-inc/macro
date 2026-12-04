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
source: backfilled
---

# fix(calls): include customName in call preview

[#3346](https://github.com/macro-inc/macro/pull/3346), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The call block (`CallRecordingSplitHeader`, `CallRecordingBody`) displays a call as `customName ?? channelName`, but the call preview endpoint was only returning `channelName`. Document mention previews for calls therefore fell back to the channel name and ignored the user-supplied / AI-generated title.

## How it was found

_not recorded_

## Prevention

- [ ] Mention a call that has a `customName` (user rename or AI-generated summary) — the mention preview shows the customName.
- [ ] Mention a call with no `customName` — the mention preview falls back to the channel name.
- [ ] Active (in-progress) calls still preview correctly with channel name.
- [ ] `cargo test -p call` passes.

## Prior art

_not recorded_

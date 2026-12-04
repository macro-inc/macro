---
pr: 7092
title: "fix: stop ringing on other devices when a call is declined"
date: 2026-10-12
area: "repo"
crates:
  - "call"
  - "document_storage_service"
  - "macro_db_client"
  - "models_soup"
  - "sdk"
  - "soup"
  - "web"
paths:
  - ".sqlx/query-6638c210bf2607e21c6267615139eddbd4a5defd711b6e6b3363965337c84ea0.json"
  - ".sqlx/query-aeb9ca755ce7dddf54c30f4b2aeb207852e97d83c9233dbe9964d5dc9536c2fe.json"
  - "apps/web/src/features/block-call/sidebar/incoming-calls.ts"
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
  - "apps/web/src/features/channel/Call/call-events.ts"
  - "apps/web/src/features/channel/Call/call-resolution.ts"
  - "apps/web/src/features/channel/Call/tests/call-events.test.ts"
  - "apps/web/src/features/channel/Call/tests/call-resolution.test.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/lib/queries/call/call.ts"
  - "apps/web/src/lib/service-clients/service-call/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecord.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/ringStatus.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "apps/web/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/RingDeclineReporter.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/RingStatePoller.swift"
  - "crates/call/src/domain/models.rs"
  - "crates/call/src/domain/ports.rs"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/domain/service/test.rs"
  - "crates/call/src/inbound/axum_router.rs"
  - "crates/call/src/inbound/axum_router/test.rs"
  - "crates/call/src/outbound/pg_call_repo.rs"
  - "crates/call/src/outbound/pg_call_repo/test.rs"
  - "crates/macro_db_client/migrations/20260927210829_call_declines.sql"
  - "crates/models_soup/src/call_record/test.rs"
  - "crates/soup/src/domain/service/tests.rs"
  - "docs/AGENT_GUIDE/channels.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/document_storage_service/src/api/swagger.rs"
severity: user-facing
source: backfilled
---

# fix: stop ringing on other devices when a call is declined

[#7092](https://github.com/macro-inc/macro/pull/7092), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Declining a Macro channel call on one device (e.g. the iPhone lock screen) previously did nothing for the user's other devices: there was no decline API, so a desktop browser or a second iOS device kept ringing until the 30s timeout, someone answered, or the call ended. This adds a per-user decline that fans out to the declining user's own devices only.

## How it was found

_not recorded_

## Prevention

- `cargo test -p call --lib` decline / ring-status filters (11 passed, including live Postgres decline repo tests).
- `cargo test -p models_soup --lib call_record` (12 passed).
- `bunx vitest run` for call-resolution + call-events (28 passed), `just check` (OK).
- Prior live dual-browser verification of cross-device dismiss still applies; this follow-up addresses review findings on call-id binding and missed-event reconciliation.
- Swift changes are not compilable in this Linux environment; reviewed by hand.

## Prior art

_not recorded_

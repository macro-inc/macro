---
pr: 14041
title: "fix(calls): load and manage saved sharing permissions"
date: 2026-12-04
area: "calls"
crates:
  - "call"
  - "channels"
  - "document_storage_service"
  - "web"
  - "sdk"
  - "sdk-mcp"
paths:
  - ".sqlx/query-62cbed734756fc23ed4fbcffc7bc150e99a8018f69b77c33a5a334f486d4426b.json"
  - ".sqlx/query-a7c71d5d21e6b495fb85d38d15280d5d1d32a1ae7d3fcab4924bb501f204d273.json"
  - ".sqlx/query-ed27915c026f1d6c92bf9d3edd792ecc343be25d46cab2710f72b18969d33bdd.json"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/core/internal/browser-test/README.md"
  - "apps/web/src/lib/core/internal/browser-test/bootstrap.ts"
  - "apps/web/src/lib/core/internal/browser-test/calendar-adapters.tsx"
  - "apps/web/src/lib/core/internal/browser-test/call-sharing-fixture.tsx"
  - "apps/web/src/lib/core/internal/browser-test/call-sharing-shell.ts"
  - "apps/web/src/lib/core/internal/browser-test/share-recipients.browser.e2e.ts"
  - "apps/web/src/lib/core/internal/browser-test/vite.config.ts"
  - "apps/web/src/lib/queries/call/call.test.tsx"
  - "apps/web/src/lib/queries/call/call.ts"
  - "apps/web/src/lib/queries/share/share-permissions.ts"
  - "apps/web/src/lib/service-clients/service-call/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/comms/call/AGENTS.md"
  - "crates/comms/call/Cargo.toml"
  - "crates/comms/call/core/src/ports.rs"
  - "crates/comms/call/core/src/service.rs"
  - "crates/comms/call/core/src/service/test.rs"
  - "crates/comms/call/inbound/src/axum_router.rs"
  - "crates/comms/call/inbound/src/axum_router/share_permissions.rs"
  - "crates/comms/call/outbound/src/pg_call_repo.rs"
  - "crates/comms/call/outbound/src/pg_call_repo/share_permissions.rs"
  - "crates/comms/call/outbound/src/pg_call_repo/share_permissions.sql"
  - "crates/comms/call/outbound/src/pg_call_repo/test.rs"
  - "crates/comms/channels/AGENTS.md"
  - "crates/comms/channels/outbound/src/pg_channels_repo.rs"
  - "crates/comms/channels/outbound/src/pg_channels_repo/tests.rs"
  - "docs/agent-guide/calls.md"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/calls/call-record.ts"
  - "packages/sdk/src/utils/verbs.ts"
  - "services/document_storage_service/src/api/swagger.rs"
severity: user-facing
source: written
---

# fix(calls): load and manage saved sharing permissions

## Symptom

The call Share menu showed only the owner and a private link scope despite saved channel and link grants. Owners could not reach channel revocation controls.

## Root cause

The shared permission loader had no call branch. The old call helper only projected owner and direct-team access from call metadata, so connecting it alone would still omit channel and link grants. The UI interpreted an absent policy as private.

## Fix

Read the complete saved policy through an owner-authorized call endpoint keyed by the durable call identity. Use it in the menu and SDK, expose read errors with retry, and explain that deleting a share message preserves its channel grant until explicitly revoked. Keep its channel-name lookup indexed by UUID in bounded batches.

## How it was found

A sharing report led to tracing the menu's loader, persisted grants, and message-deletion side effects.

## Prevention

Database review caught a text cast in the newly used channel-preview query that prevented its UUID primary key from narrowing reads; the query now binds UUIDs and caps each batch at 500.

Browser coverage exercises the real share loader and controls on desktop and phones, including a failed background refresh that retains the last loaded policy. Repository tests read, revoke, and reread grants while checking effective user access and preserving other grants. Domain tests cover the typed owner read, wrong-entity receipts, and missing policy behavior.

## Prior art

- [#4790](https://github.com/macro-inc/macro/pull/4790): A missing call-loader permission previously made the UI show a fallback access level.
- [#6536](https://github.com/macro-inc/macro/pull/6536): The call adapter projected only owner and direct-team access, not channel or link grants.
- [#8841](https://github.com/macro-inc/macro/pull/8841): Shared permission-query extraction omitted the call branch.
- [#13485](https://github.com/macro-inc/macro/pull/13485): Imported-call direct-team eligibility must remain independent of channel and link grants.

---
pr: 7403
title: "fix(databases): distinguish awareness peers across tabs"
date: 2026-10-02
area: "databases"
crates:
  - "databases"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/block-database/components/database-table.tsx"
  - "apps/web/src/features/block-database/queries/table-rows.ts"
  - "apps/web/src/lib/queries/storage/databases-sync.test.ts"
  - "apps/web/src/lib/queries/storage/databases-sync.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/awareness.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/databases/src/domain/models.rs"
  - "crates/databases/src/domain/service/test/awareness.rs"
  - "crates/databases/src/outbound/gateway_event_publisher/test.rs"
  - "docs/AGENT_GUIDE/databases.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(databases): distinguish awareness peers across tabs

[#7403](https://github.com/macro-inc/macro/pull/7403), merged 2026-10-02.

## Symptom

Two tabs using the same account could not see each other's database selections. One tab leaving could remove the other tab's presence.

## Root cause

`databases-sync.ts` identified viewers by user ID and discarded every relay from the signed-in user.

## Fix

Each mounted database client sends an optional random peer ID alongside the authenticated user. Awareness ordering, leave cleanup, and colors use peer identity when available. The rows source also adds refresh failure tracing.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/storage/databases-sync.test.ts` covers independent same-user peers. `crates/databases/src/domain/service/test/awareness.rs` and `crates/databases/src/outbound/gateway_event_publisher/test.rs` update relay coverage for the field.

## Prior art

None found.

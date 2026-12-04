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
source: backfilled
---

# fix(databases): distinguish awareness peers across tabs

[#7403](https://github.com/macro-inc/macro/pull/7403), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Database awareness previously keyed viewers by user ID and discarded every relay from the current user. Two tabs signed into the same account could not see each other, and one tab leaving could remove another tab’s presence.

Each mounted database client now generates a random peer ID alongside its authenticated user identity. Presence, ordering, departure, and colors distinguish peers; stale relays cannot resurrect a departed peer. Clients that omit the optional peer ID remain compatible. The storage API schema and generated clients are updated.

Also adds a `database.rows.read_refresh` span and structured failure logging to identify the reported post-edit refresh warning. This is diagnostic instrumentation; the dev refresh failure and AI chat stuck on “Working…” are not yet diagnosed or fixed by this PR.

Validation: 39 awareness/row-source tests and 33 awareness/table tests passed (overlapping suites), three Rust awareness tests passed, full web TypeScript check and `just check` passed. Chromium verified two clients with the same user see separate peers, ignore their own echoes, and remove only the departed peer. All five QC review categories passed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/storage/databases-sync.test.ts`

## Prior art

_not recorded_

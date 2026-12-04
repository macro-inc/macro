---
pr: 7397
title: "fix(gql): email mutations can not block queue"
date: 2026-10-06
area: "gql"
crates:
  - "cache-core"
  - "cache-turso"
  - "cache-wasm"
  - "client"
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/draft-sync-status.test.tsx"
  - "apps/web/src/features/email-compose/components/draft-sync-status.tsx"
  - "apps/web/src/features/email-compose/components/mobile-reply-toolbar.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/core/local-draft.test.ts"
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/core/recipient-conversion.ts"
  - "apps/web/src/features/email-compose/primitives/attachment-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/attachment-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-autosave.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-autosave.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-save-notice.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-form-state.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-thread/core/thread-messages.test.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.ts"
  - "apps/web/src/features/email-thread/email-thread.test.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.test.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.ts"
  - "apps/web/src/features/email-thread/queries/offline-reply.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/features/email-thread/views/thread-reply-input.test.tsx"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/lib/core/auth/logout.test.ts"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/exchange/optimistic.ts"
  - "apps/web/src/lib/graphql-cache/host/retirable-host.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/graphql-cache/host/types.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/wasm-module.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.ts"
  - "apps/web/src/lib/queries/email/attachment.test.tsx"
  - "apps/web/src/lib/queries/email/attachment.ts"
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.ts"
  - "apps/web/src/lib/queries/email/local-draft-source.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-source.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/shared-mail-backfill.test.ts"
  - "apps/web/tauri/graphql_cache_plugin/src/commands.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/soup.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "crates/client/cache-core/src/engine.rs"
  - "crates/client/cache-core/src/queue.rs"
  - "crates/client/cache-core/tests/email_archive_optimistic.rs"
  - "crates/client/cache-core/tests/email_draft_optimistic.rs"
  - "crates/client/cache-core/tests/grouped_optimistic.rs"
  - "crates/client/cache-core/tests/identity_commit.rs"
  - "crates/client/cache-core/tests/mutation_queue.rs"
  - "crates/client/cache-core/tests/optimistic.rs"
  - "crates/client/cache-core/tests/predicate.rs"
  - "crates/client/cache-core/tests/property_assignment_optimistic.rs"
  - "crates/client/cache-core/tests/query_inspection.rs"
  - "crates/client/cache-core/tests/record_selection.rs"
  - "crates/client/cache-core/tests/search.rs"
  - "crates/client/cache-core/tests/search_buckets.rs"
  - "crates/client/cache-core/tests/viewer_fields.rs"
  - "crates/client/cache-turso/src/storage/test/projection_writes.rs"
  - "crates/client/cache-turso/tests/draft_identity.rs"
  - "crates/client/cache-turso/tests/engine_turso.rs"
  - "crates/client/cache-turso/tests/predicate.rs"
  - "crates/client/cache-wasm/src/shell.rs"
paths_total: 118
severity: user-facing
source: backfilled
---

# fix(gql): email mutations can not block queue

[#7397](https://github.com/macro-inc/macro/pull/7397), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/components/draft-sync-status.test.tsx`
- `apps/web/src/features/email-compose/core/local-draft.test.ts`
- `apps/web/src/features/email-compose/primitives/attachment-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-autosave.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-identity.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts`
- `apps/web/src/features/email-compose/views/email-compose.test.tsx`
- `apps/web/src/features/email-compose/views/reply-input.test.tsx`
- `apps/web/src/features/email-thread/core/thread-messages.test.ts`
- `apps/web/src/features/email-thread/email-thread.test.tsx`
- `apps/web/src/features/email-thread/primitives/email-thread-state.test.ts`
- `apps/web/src/features/email-thread/primitives/optimistic-send.test.ts`
- `apps/web/src/features/email-thread/queries/offline-reply.test.ts`
- `apps/web/src/features/email-thread/views/thread-reply-input.test.tsx`
- `apps/web/src/lib/core/auth/logout.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/graphql-cache/host/tauri-host.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`

## Prior art

_not recorded_

---
pr: 6909
title: "fix(email): stabilize GraphQL read and archive flows"
date: 2026-09-24
area: "email"
crates:
  - "cache-core"
  - "cache-wasm"
  - "client"
  - "complete_graph"
  - "document_storage_service"
  - "email"
  - "graphql_email"
  - "graphql_soup"
  - "models_soup"
  - "soup"
  - "web"
paths:
  - ".sqlx/query-2c60fb423d81ccbc6e60091061c57d5ab0dc8957809fc47554a1ebf416e7a6f0.json"
  - "Cargo.lock"
  - "apps/web/src/features/email-thread/thread-completion-adapter.tsx"
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-query.ts"
  - "apps/web/src/features/email-view/queries/email-search.ts"
  - "apps/web/src/features/email-view/queries/read-admission.test.ts"
  - "apps/web/src/features/email-view/queries/read-admission.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/graphql-cache/generated/entity-resolver-schema.ts"
  - "apps/web/src/lib/queries/email/integration.test.ts"
  - "apps/web/src/lib/queries/email/integration.ts"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-email-archive-state.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/email-archive-state.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/client/cache-core/tests/email_archive_optimistic.rs"
  - "crates/client/cache-wasm/Cargo.toml"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/email_archive.rs"
  - "crates/email/fixtures/email_thread_archive.sql"
  - "crates/email/fixtures/email_thread_archive_failure.sql"
  - "crates/email/src/domain/models/error.rs"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/label.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_archive.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_unread.rs"
  - "crates/graphql_email/src/mutation.rs"
  - "crates/graphql_email/src/mutation/test.rs"
  - "crates/graphql_email/src/mutation/test/archive.rs"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/mutation_thread.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "crates/models_soup/src/email_thread.rs"
  - "crates/soup/src/domain/service.rs"
  - "crates/soup/src/inbound/axum_router/tests.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/main.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(email): stabilize GraphQL read and archive flows

[#6909](https://github.com/macro-inc/macro/pull/6909), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add GraphQL archive/Done, Mark Not Done, Undo and Redo with normalized-cache optimism and ordered durable replay; keep the GraphQL-disabled REST path.
- Retain replica-backed Soup reads alongside the primary-backed email writer. Ordinary GraphQL/REST Soup queries and realtime Soup hydration use the replica; email mutations and their uncached reply reloads use the primary.
- Preserve row position and focus after Mark Read while keeping read filtering **server-side before pagination**, for both mailbox lists and search. Bounded, balanced ID-scoped retention lookups omit only read status and preserve all other filters and search text.
- Propagate queued archive disposition through callers so REST/TanStack refreshes cannot overwrite pending intent.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/email-query.test.ts`
- `apps/web/src/features/email-view/queries/read-admission.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/lib/queries/email/integration.test.ts`
- `apps/web/src/lib/queries/email/read-state-graphql.test.tsx`
- `crates/client/cache-core/tests/email_archive_optimistic.rs`
- `crates/soup/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_

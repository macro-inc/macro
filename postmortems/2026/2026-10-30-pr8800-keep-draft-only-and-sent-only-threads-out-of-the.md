---
pr: 8800
title: "fix(email): keep draft-only and sent-only threads out of the inbox"
date: 2026-10-30
area: "email"
crates:
  - "agent_code_mode"
  - "complete_graph"
  - "email"
  - "email_db_client"
  - "graphql_email"
  - "macro_db_client"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".sqlx/query-0605af3ba2deaa9d7cddf58ffedab7f6fecf23fb54f511e8d9ce7484b52e5ed4.json"
  - ".sqlx/query-1b326cd217056a6f152b40894290b8f00fdae955a2c4714a1419b3db0c2542ec.json"
  - ".sqlx/query-56b9f3585b2428acc8183db1d7dc57d98a2939a2572313084ee8425951ee96f3.json"
  - ".sqlx/query-7401ce4450ee890694dbe7657b8f289c3085c40a0064b3e2287ea61ce4e76fcf.json"
  - ".sqlx/query-75e7a821188bd178bf9b8c47d7bdc745af3c9a26b436030b46d331cad207f869.json"
  - ".sqlx/query-771d5c33b7cf11e4cf78990c047d9238e094c499479994e52651a746e7509689.json"
  - ".sqlx/query-a8ca32261cb8b9ebd1545b07f577f805c9423ef015f998823db6f911c1a33347.json"
  - ".sqlx/query-c8f5853151f129385fa725880a71a1288bc433d6b2c22afdf5560098451a5e03.json"
  - ".sqlx/query-eba1b3c051a9a314d874e42dd23b42abb5b2f9a4a49025139e7371496a3462d4.json"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle-source.test.tsx"
  - "apps/web/src/features/email-thread/core/email-thread.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/features/email-thread/tests/fixtures.ts"
  - "apps/web/src/features/email-thread/thread-completion-adapter.test.ts"
  - "apps/web/src/features/email-thread/thread-completion-adapter.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/components/EmailRowActions.test.tsx"
  - "apps/web/src/features/email-view/components/EmailRowActions.tsx"
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/features/next-soup/actions/can-mark-not-done.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.browser.e2e.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.test.ts"
  - "apps/web/src/lib/queries/email/graphql/mapper.test.ts"
  - "apps/web/src/lib/queries/email/graphql/mapper.ts"
  - "apps/web/src/lib/queries/email/graphql/optimistic-thread.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "apps/web/src/lib/queries/email/thread-fresh.test.ts"
  - "apps/web/src/lib/queries/email/thread-redirect.test.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/fixtures.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.test.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/apiThread.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/complete_graph/src/edges.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/src/domain/models/thread.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/domain/service/draft/test.rs"
  - "crates/email/src/inbound/axum/api_types/thread.rs"
  - "crates/email/src/outbound/email_pg_repo/db_types.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer.rs"
  - "crates/email/src/outbound/email_pg_repo/test/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/threads/insert/test.rs"
  - "crates/email_db_client/src/threads/update.rs"
  - "crates/email_db_client/src/threads/update/test.rs"
  - "crates/graphql_email/src/loaders/test.rs"
  - "crates/graphql_email/src/objects.rs"
  - "crates/macro_db_client/migrations/20261030161353_email_thread_received_mail.sql"
  - "docs/agent-guide/email.md"
  - "packages/sdk-docs/reference/generated/email/types.gen/type-aliases/ApiThread.md"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(email): keep draft-only and sent-only threads out of the inbox

[#8800](https://github.com/macro-inc/macro/pull/8800), merged 2026-10-30.

## Symptom

Draft-only mail could appear in Inbox, and sent-only threads could offer Mark as not done even though the service rejected it.

## Root cause

Inbox and action gating lacked a shared received-mail fact. Provider-synced drafts could also lose their local draft identity.

## Fix

The email backend persists `has_received_mail` and uses mailbox draft state to identify drafts. Email thread projections expose the field, and `EmailList.tsx` gates unarchive through `canMarkNotDone`.

## How it was found

_not recorded_

## Prevention

Email repository thread and mailbox draft tests cover inbox eligibility and draft behavior. `make-mark-not-done-action.test.ts` covers action eligibility.

## Prior art

None found.

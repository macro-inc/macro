---
pr: 7655
title: "fix(email): refresh delivered reminders and Signal ordering"
date: 2026-10-07
area: "email"
crates:
  - "cache-wasm"
  - "client"
  - "complete_graph"
  - "email"
  - "graphql_email"
  - "soup_filter_cache_adapter"
  - "web"
paths:
  - ".sqlx/query-b7f3ed2f896b58f880a145248447ef7f1126d16ee52b8957da6320d5589c184d.json"
  - "Cargo.lock"
  - "apps/web/src/features/notifications/tests/notification-updates.test.ts"
  - "apps/web/src/features/notifications/use-notification-updates.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.html"
  - "apps/web/src/lib/queries/email/graphql/mapper.test.ts"
  - "apps/web/src/lib/queries/email/graphql/optimistic-thread.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "apps/web/src/lib/queries/reminders/email-collection-refresh.test.tsx"
  - "apps/web/src/lib/queries/reminders/email-collection.ts"
  - "apps/web/src/lib/queries/reminders/email-followup.test.ts"
  - "apps/web/src/lib/queries/reminders/email-followup.ts"
  - "apps/web/src/lib/queries/reminders/email-refresh.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "crates/client/cache-wasm/Cargo.toml"
  - "crates/complete_graph/src/edges.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/src/domain/models/thread.rs"
  - "crates/email/src/outbound/email_pg_repo/test/followup.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/graphql_email/src/loaders/test.rs"
  - "crates/graphql_email/src/objects.rs"
  - "crates/soup_filter_cache_adapter/src/mail.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test/drafts.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test/reminders.rs"
  - "docs/AGENT_GUIDE/reminders.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(email): refresh delivered reminders and Signal ordering

[#7655](https://github.com/macro-inc/macro/pull/7655), merged 2026-10-07.

## Symptom

Delivered reminders could stay in Reminders. Cached Signal could sort returned email threads by their original date or omit sent-only threads.

## Root cause

The reminder delivery update did not reconcile email and reminder membership, and the cached list relied on an inbound timestamp for Signal ordering.

## Fix

Refresh follow-up state on email reminder notifications and refetch the collection on focus or reactivation. Expose `reminderReturnedAt` in authorized GraphQL metadata and use it with inbound time when sorting cached Signal.

## How it was found

_not recorded_

## Prevention

Add delivery and reload coverage in `notification-updates.test.ts` and `email-collection-refresh.test.tsx`. Add projected ordering tests in `soup_filter_cache_adapter/src/mail/test/reminders.rs` and `mail-projection.browser.e2e.ts`.

## Prior art

None found.

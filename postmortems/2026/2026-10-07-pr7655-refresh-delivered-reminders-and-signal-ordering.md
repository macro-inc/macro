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
source: backfilled
---

# fix(email): refresh delivered reminders and Signal ordering

[#7655](https://github.com/macro-inc/macro/pull/7655), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Delivered email reminders could linger in Reminders after their notification fired. Cached Signal also sorted returned threads by their original inbound date, and omitted sent-only threads with no inbound timestamp.

Refresh reminder membership and email state on delivery notifications, and refetch Reminders on focus or reactivation. Expose the existing return timestamp through authorized email metadata and use the later of inbound time and return time for cached inbox ordering. Include older-message, sent-only, partial-update, and missed-notification regressions.

The nullable GraphQL field requires the backend schema before the new frontend queries. The SDL change rebuilds persisted caches; the WASM package version is bumped. No database migration or dispatcher timing change.

Validation:
- 67 frontend tests for reminder refresh, notifications, and email GraphQL behavior.
- Rust package suites: email with all features (510 tests), cache adapter (75), GraphQL email (43), and complete graph (58).
- Six Chromium tests against the real WASM/OPFS cache, including reminder delivery ordering.
- TypeScript, `just check`, GraphQL generation checks, and workspace SQLx preparation against an isolated local database.

Authorization and reminder business policy remain in the email domain service; the GraphQL adapter uses the existing authorized, batched metadata read.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/tests/notification-updates.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.html`
- `apps/web/src/lib/queries/email/graphql/mapper.test.ts`
- `apps/web/src/lib/queries/email/graphql/thread.test.ts`
- `apps/web/src/lib/queries/reminders/email-collection-refresh.test.tsx`
- `apps/web/src/lib/queries/reminders/email-followup.test.ts`

## Prior art

_not recorded_

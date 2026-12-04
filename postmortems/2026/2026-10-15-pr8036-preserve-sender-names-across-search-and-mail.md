---
pr: 8036
title: "fix(email): preserve sender names across search and mail"
date: 2026-10-15
area: "email"
crates:
  - "cache-core"
  - "cache-wasm"
  - "client"
  - "complete_graph"
  - "email"
  - "graphql_soup"
  - "web"
paths:
  - ".sqlx/query-3a9dfc8ca3396142281094ed38220134407f4f434a2826b66d28bd767539fa20.json"
  - ".sqlx/query-5c8ae1b7162df79140297c6cbe9393754be0a06d80b7586fb055d14b4beed010.json"
  - "Cargo.lock"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/email-participants.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/email-participants.html"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/email-participants.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/playwright.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/vite.config.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "crates/client/cache-core/src/search/changes.rs"
  - "crates/client/cache-core/src/search/changes/test.rs"
  - "crates/client/cache-core/tests/email_participants.rs"
  - "crates/client/cache-wasm/Cargo.toml"
  - "crates/complete_graph/src/sdl_test.rs"
  - "crates/email/fixtures/email_sender_names.sql"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/sender_names.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/graphql_soup/src/objects.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(email): preserve sender names across search and mail

[#8036](https://github.com/macro-inc/macro/pull/8036), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

GitHub notifications share `user@example.com` while each message has its own From display name. Macro normalized those senders by contact ID, so loading another notification could overwrite sender names across Mail and empty-query Search rows and hover cards.

Add embedded GraphQL sender values and select them in the web client. Keep the legacy participants field available and deprecated for older clients. Mail previews now prefer the message's From name, with the address-book name as fallback. Update the schema, generated client, SQLx query metadata, and cache-wasm version.

Deploy the backend before the frontend so the new `senders` field is available. No database migration or search reindex is needed.

Validation after merging main:
- 487 email tests, 93 GraphQL tests, and 294 cache tests passed (one existing ignored cache test).
- 57 focused frontend tests and full TypeScript checking passed.
- Chromium regression passed through the real worker/WASM cache, preserving distinct sender names after another thread loads. Full Mail UI verification against a deployed backend remains for rollout.
- `just check` and `cargo deny check` passed. The exported SDL matches the combined schema, and the GraphQL client was regenerated from it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/worker/browser-test/email-participants.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/email-participants.html`
- `apps/web/src/lib/graphql-cache/worker/browser-test/email-participants.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/playwright.config.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/vite.config.ts`
- `crates/client/cache-core/tests/email_participants.rs`
- `crates/complete_graph/src/sdl_test.rs`

## Prior art

_not recorded_

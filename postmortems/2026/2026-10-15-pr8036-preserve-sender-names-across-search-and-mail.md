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
source: enriched
---

# fix(email): preserve sender names across search and mail

[#8036](https://github.com/macro-inc/macro/pull/8036), merged 2026-10-15.

## Symptom

Loading a notification email could change another email's sender display name in Mail or Search.

## Root cause

Normalization used the sender's shared contact ID, although each message supplied its own From display name.

## Fix

Select embedded `senders` in GraphQL and map them with `contactId`. Mail previews prefer the message's From name and fall back to the contact name.

## How it was found

The PR records a Chromium reproduction using the real worker cache.

## Prevention

Added coverage in `cache-core/tests/email_participants.rs`, `cache-core/src/search/changes/test.rs`, and `email_pg_repo/test/sender_names.rs`.

## Prior art

None found.

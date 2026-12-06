---
pr: 6172
title: "fix(email): include viewed history in backfill catch-up"
date: 2026-09-04
area: "email"
crates:
  - "email"
  - "graphql_soup_filter_input"
  - "item_filters"
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/email/src/outbound/email_pg_repo/dynamic/filters.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "crates/email/src/outbound/email_pg_repo/test/dynamic_query.rs"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/item_filters/src/ast/email.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(email): include viewed history in backfill catch-up

[#6172](https://github.com/macro-inc/macro/pull/6172), merged 2026-09-04.

## Symptom

Email backfill could skip an item after its viewed timestamp moved it ahead of the scan cursor.

## Root cause

`withUpdatedSince` filtered catch-up on the email's update timestamp alone, while the scan order incorporated viewed history.

## Fix

`backfill.ts` uses an update-or-viewed watermark and bumps the backfill version. The email query filters support the viewed-at predicate for the server-side lookup.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/test/dynamic_query.rs` adds coverage for preserving both branches in a mixed OR query.

## Prior art

None found.

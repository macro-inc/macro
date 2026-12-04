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
source: backfilled
---

# fix(email): include viewed history in backfill catch-up

[#6172](https://github.com/macro-inc/macro/pull/6172), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes a bug which can skip over backfill items due to their viewed at timestamp changing on the server

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/backfill.test.tsx`
- `crates/email/src/outbound/email_pg_repo/dynamic/tests.rs`

## Prior art

_not recorded_

---
pr: 6227
title: "fix(inbox): keep noise emails out of the Signal feed"
date: 2026-09-05
area: "inbox"
crates:
  - "complete_graph"
  - "email"
  - "graphql_soup"
  - "models_soup"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-0f7f132f49d191ddb595ee96ac8fdae7e1c8f504512bb2d84121b091732bb8d4.json"
  - ".sqlx/query-1aef6a40e8e03448ab2016ee496e1ad6a648bc58af9743243462b0919bbc7931.json"
  - ".sqlx/query-395d05018003ef5f3fc51012476f199a0e9683908ace54e33641f041270bdb43.json"
  - ".sqlx/query-523326bd4435e4f15ca5e0cc7f015e99eac0492d7e855375a0389e246c400049.json"
  - ".sqlx/query-5fa203a68fdb92d9d67f4b1083f24d2cfe7a48a65e6773d712d84c42e45b3e79.json"
  - ".sqlx/query-5fc28ed3d53550bec9f1d5fdd1c330f4678e3d3d44f1369bdd0b31f21600fdb1.json"
  - ".sqlx/query-836ce70023dde942fb6c49c76901919d486794aef06d9296b91c7f13ad846d1c.json"
  - ".sqlx/query-9a4d3cd17bbfd022b2097a3c661cdf23a4a1c1d900d9a0267b1b38a054c49dc3.json"
  - ".sqlx/query-aea725c64b24cf6398654b328805d0ba6e56e90e6ad4939b82ea8b3c37255048.json"
  - ".sqlx/query-b58ccd6afec0fb6636951e7cdb17390b5d1e56dbaa6b8e59bc35e2a2e4937c34.json"
  - ".sqlx/query-d17577d25f10e6796f24894efcd0254cd02f21ca593b1a32d08ba6388621b623.json"
  - ".sqlx/query-d742a92f0fe0ee9d7804e59bf37182fb33d0dcc2df012cdc4eed91e8994ca2b7.json"
  - ".sqlx/query-dbf0fd2211d5f6abb9f46bec774284450a3362181f78906db7aeaf497efc30dc.json"
  - "apps/web/src/features/inbox-view/queries/inbox-item-filter.test.ts"
  - "apps/web/src/features/inbox-view/queries/inbox-item-filter.ts"
  - "apps/web/src/features/inbox-view/queries/use-inbox-query.ts"
  - "apps/web/src/features/next-soup/filters/email-signal.test.ts"
  - "apps/web/src/features/next-soup/filters/email-signal.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/lib/queries/soup/grouped/create-grouped-soup-queries.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/grouped-operations.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/utils.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupEmailThreadPreview.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/src/domain/models/preview.rs"
  - "crates/email/src/outbound/email_pg_repo/db_types.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/all_mail.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/important.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/new_inbox.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/other_inbox.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/starred.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/user_label.rs"
  - "crates/graphql_soup/src/objects.rs"
  - "crates/models_soup/src/email_thread.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(inbox): keep noise emails out of the Signal feed

[#6227](https://github.com/macro-inc/macro/pull/6227), merged 2026-09-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Websocket inserts and restores prepended email threads into whichever inbox tab was cached regardless of importance — both Signal and Noise compile to `emailView: 'inbox'` queries and had no insert gate, so a noise email sat in Signal until an unrelated refetch. Adds an insert-only `meta.insertFilter` (never applied to server-fetched rows) registered by both the composable inbox and the legacy SoupView inbox/mail tabs, bound to each query's own tab/importance state. The gate reads the denormalized `email_threads.is_signal`, now exposed on the REST and GraphQL soup email payloads; a row cached before the field shipped matches neither tab and waits for the next fetch.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/inbox-view/queries/inbox-item-filter.test.ts`
- `apps/web/src/features/next-soup/filters/email-signal.test.ts`
- `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_

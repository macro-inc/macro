---
pr: 5592
title: "fix(email): backfill not working and block not loading from cache data"
date: 2026-08-12
area: "email"
crates:
  - "email"
  - "soup"
  - "web"
paths:
  - "apps/web/src/features/block-email/component/Block.tsx"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/soup/src/domain/service.rs"
  - "crates/soup/src/domain/service/tests.rs"
severity: user-facing
source: enriched
---

# fix(email): backfill not working and block not loading from cache data

[#5592](https://github.com/macro-inc/macro/pull/5592), merged 2026-08-12.

## Symptom

Email data backfill failed in the GraphQL flow, and the email block could open without loading thread data.

## Root cause

The block derived its fetch ID from loaded thread data. The imperative fetch used the REST query even with GraphQL enabled, and the minimum preview fetch size was too high for batched loading.

## Fix

Use the block ID as the thread ID in `Block.tsx` and route `fetchAndCacheThread` through GraphQL when enabled. Update the backfill queries and reduce the backend preview fetch minimum.

## How it was found

_not recorded_

## Prevention

Update `crates/soup/src/domain/service/tests.rs` alongside the changed backfill fetch limits.

## Prior art

None found.

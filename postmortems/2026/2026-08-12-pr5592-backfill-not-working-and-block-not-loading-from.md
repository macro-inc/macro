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
source: backfilled
---

# fix(email): backfill not working and block not loading from cache data

[#5592](https://github.com/macro-inc/macro/pull/5592), merged 2026-08-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Updates backfill query for email thread and messages
- Update block to use block id as the thread id to fetch data
- Updates the `fetchAndCacheThread` function to use graphql when the feature flag is active
- Reduces the backend min fetch limit to support being able to fetch multiple email threads and their messages while still fitting in the email content loader limit

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/soup/src/domain/service/tests.rs`

## Prior art

_not recorded_

---
pr: 4534
title: "fix(favorites): use uuid comparison for channel/message/email joins"
date: 2026-07-06
area: "favorites"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-125c32f6efd3f81dbd4a01e20aeb668399f153c44c0ac147af1612cac86f1360.json"
  - "rust/cloud-storage/.sqlx/query-36a185a68b67c421880ace1b043b023106f3890102b5a71a5172d8fd401fba9c.json"
  - "rust/cloud-storage/favorites/src/outbound/pg_favorites_repo.rs"
  - "rust/cloud-storage/favorites/src/outbound/pg_favorites_repo/tests.rs"
severity: user-facing
source: enriched
---

# fix(favorites): use uuid comparison for channel/message/email joins

[#4534](https://github.com/macro-inc/macro/pull/4534), merged 2026-07-06.

## Symptom

Listing favorites could perform full scans of the channel, message and email-thread tables.

## Root cause

The joins in `pg_favorites_repo.rs` cast each indexed UUID table key to text to compare it with the stored favorite ID.

## Fix

Convert valid favorite IDs to UUID in a lateral expression and join against the native UUID keys. Invalid IDs yield a null comparison value so the list can still return those favorites without hydration.

## How it was found

_not recorded_

## Prevention

Add `list_favorites_hydrates_uuid_keyed_entities` in `favorites/src/outbound/pg_favorites_repo/tests.rs` to check channel hydration and invalid-ID handling.

## Prior art

None found.

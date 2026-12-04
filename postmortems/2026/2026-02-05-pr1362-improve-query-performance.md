---
pr: 1362
title: "fix(soup): Improve query performance"
date: 2026-02-05
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/comms/justfile"
  - "rust/cloud-storage/comms/src/outbound/http/user_repo.rs"
  - "rust/cloud-storage/document_storage_service/justfile"
  - "rust/cloud-storage/email/src/domain/service.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo.rs"
  - "rust/cloud-storage/frecency/src/domain/services.rs"
  - "rust/cloud-storage/frecency/src/outbound/postgres.rs"
  - "rust/cloud-storage/frecency/src/outbound/postgres/dynamic.rs"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-0e124775055015b822196bac04d7421635befe41752d32bceaf5ab66e9215cc8.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-18d2885f4c7a6ffd835a5d661ec5e81dd143cd4a51873e92050a0beedbbb86cb.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-270c1f7ab00df1095282625b0766522d883948bc3589eb9a70fffa7787710bbf.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-530ba9c14f6f9e857023f66fa06cf632d4f2122183631ee8ae15902cd870cac3.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-b4edf0877afce79c1811f30b172520e11c357ef671da3ae1a651be27d01984a3.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-d1d1519e0bdb30ddcbaa6d602bc04617613bb21df0e7728150e74b4125d28a59.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fab2fcdcfa7c81426ffddfb934b7c5eade3811d3ec8b5ab962c3dc9fd7886e9b.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-fef80a0b809980ea8efbf49087aff2dd8c12edd081ad759855474fd9a4d1916d.json"
  - "rust/cloud-storage/macro_db_client/fixtures/expanded_cursor_soup_exhaustive.sql"
  - "rust/cloud-storage/macro_db_client/fixtures/sorting_expanded_items.sql"
  - "rust/cloud-storage/soup/.sqlx/query-1435acbba365796ddcb6ddbef86f4ebf664cffc44082996f6b60a60373c28f75.json"
  - "rust/cloud-storage/soup/.sqlx/query-1b324f7419bf6620c5eae611b237ee202fb2b3b011422dc27f351a2c3d10813c.json"
  - "rust/cloud-storage/soup/.sqlx/query-31df7fdfa81e8a92373c62309b14486268a5a99e5371e7f08fab2716d7688192.json"
  - "rust/cloud-storage/soup/.sqlx/query-35aa1ada3371fd09902d19b1218c2034a348d30889a11f28b98a9e4a0daf4525.json"
  - "rust/cloud-storage/soup/.sqlx/query-3e259ea5cbdcfae4334cb0125de6423fa95a0c127fbeba0a59d7096b0177c072.json"
  - "rust/cloud-storage/soup/.sqlx/query-3f3b5a5d8734e3748d4e29d64cfa89baff99dae621e7cbd7a10017beec9485c8.json"
  - "rust/cloud-storage/soup/.sqlx/query-41682a8f6e1e2fb8836f76ca3ceab5fe676b45c9942ec0c99486c03e52733a47.json"
  - "rust/cloud-storage/soup/.sqlx/query-5fabf029c6dd06505963dab2b60eccb8ea77088f535970dbcf5f80d57a9a4c5b.json"
  - "rust/cloud-storage/soup/.sqlx/query-63492b018803ce26db5891964a0f52f37d2f54bd8243265c6561f4423af8617c.json"
  - "rust/cloud-storage/soup/.sqlx/query-6abeabf893d033f575f7814b49d57ac0f37d2a2f012002d01453e698f120fd96.json"
  - "rust/cloud-storage/soup/.sqlx/query-732141210551d42218ce027266c6dfa3dd1f0ddb2c37493ed1235fe488073d89.json"
  - "rust/cloud-storage/soup/.sqlx/query-7ae5368ee01e670dcc9804096f3d3e9dcab6dcebcb601bfb1ed190dbda0ff37f.json"
  - "rust/cloud-storage/soup/.sqlx/query-827b998f442f5f6cb6ff85dc35f01c5782128a4cb9a020e22ab83a24a6c2b4f5.json"
  - "rust/cloud-storage/soup/.sqlx/query-8deba8192e4d2c9e483de10142ec78795082cc722c3f8791b993ecc396ad5fbf.json"
  - "rust/cloud-storage/soup/.sqlx/query-9cd40fbb1ade51e9e0d49792839d1a363cada017252a6f653c2272608189bcc4.json"
  - "rust/cloud-storage/soup/.sqlx/query-9e45ba072fbc5266f7edba0fecb99d19192e10139d6ea089be4a3a4a7923361c.json"
  - "rust/cloud-storage/soup/.sqlx/query-b370ac2ac7ace6911ff13454d24ff42b906dcc72b2fb4bcd783b8cb7c06ceab4.json"
  - "rust/cloud-storage/soup/.sqlx/query-b9570b07121de0df914dd0579cc92a5e92973cf114526f80dbe7ab714493090b.json"
  - "rust/cloud-storage/soup/.sqlx/query-be27b72f7077a2c90876e68ab617a2c6fc2d39f2c114ad027b7c0dec7f58502a.json"
  - "rust/cloud-storage/soup/.sqlx/query-c12b511f8fbe853ce8e5489db2468ee8a07030cb234bc0a10bc014c493b8e9c2.json"
  - "rust/cloud-storage/soup/.sqlx/query-c6f8bb6a2a9cda820cf54efb5e4ff8b048d735cfcc23716612f2ee66a8c7151c.json"
  - "rust/cloud-storage/soup/.sqlx/query-db2a1d38763a3639c61d093c4be67c135a99719555af1d4dcf71ae497a56533c.json"
  - "rust/cloud-storage/soup/.sqlx/query-dc836e7dd12a3df4a05ba072af32cb1aca7d6b8c20e636adff6fb3977577e62a.json"
  - "rust/cloud-storage/soup/.sqlx/query-e0b90388e3a9f7dbd1e6586cb0633b0d2d39d64dcc88a0f0c5cd310303e7dc92.json"
  - "rust/cloud-storage/soup/.sqlx/query-e3502d4611d734fa9d27c17c3adb0785d06317da255894345de287a654f24fc3.json"
  - "rust/cloud-storage/soup/.sqlx/query-edce1ca1979c9bd7c42f7e89d80a8d25037d25951b1f406dddb8d62cc13f74f0.json"
  - "rust/cloud-storage/soup/.sqlx/query-f2d5d7aea9918978cd69c14f8afe24156c2fa387e001ee8eaf57e4a70a106069.json"
  - "rust/cloud-storage/soup/src/domain/service.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/by_cursor.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/by_ids.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/unexpanded/by_cursor.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/unexpanded/by_ids.rs"
severity: user-facing
source: enriched
---

# fix(soup): Improve query performance

[#1362](https://github.com/macro-inc/macro/pull/1362), merged 2026-02-05.

## Symptom

The expanded Soup cursor query took about 1.2 seconds for a large account, and equal timestamps could produce inconsistent pagination.

## Root cause

`expanded_generic_cursor_soup` joined full item details before limiting its results. Cursor queries used `updated_at` as the secondary sort key, which could tie again.

## Fix

The expanded query uses a `TopItems` CTE to filter and limit rows before joining the full details. It also changes the access grant lookup to `ANY(ARRAY(...))`. Expanded, unexpanded, and dynamic queries order equal sort timestamps by item ID.

## How it was found

The PR records a query measurement of about 1.2 seconds before the change and 300 ms afterward.

## Prevention

`rust/cloud-storage/macro_db_client/fixtures/expanded_cursor_soup_exhaustive.sql` adds cases for access isolation, deleted items, nested projects, task status, sort methods, and pagination. `sorting_expanded_items.sql` updates the expected equal-timestamp ordering.

## Prior art

None found.

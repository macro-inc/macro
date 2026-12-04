---
pr: 6352
title: "fix(soup): group by query performance"
date: 2026-09-11
area: "soup"
crates:
  - "soup"
paths:
  - ".sqlx/query-0912a0912bc058ca42843caa1595a4bb4198de7c4cb6d2f1e42fac2267a4866b.json"
  - ".sqlx/query-1176d102637cc13aed0121feb6f0d3799e150c099bcccbf1b809b00d075338f1.json"
  - ".sqlx/query-217acdbed6242ff0c4b45c2d2d20fabf7819587af3f045b0bbcd500b6f9c5107.json"
  - ".sqlx/query-3a1113165192ebbcfc408f47ac619aa213e32acb94b1d488e35a090e67c25cfa.json"
  - ".sqlx/query-3b2593c3b32464aeaf6a745998a2d899f543873636d1d45c69d5773f6722ab3c.json"
  - ".sqlx/query-3c24ed41ba475636af7da1ea9033cba24cfff815ba342cd53a2f3db3a4df775a.json"
  - ".sqlx/query-4800f97cdff83b99d03f828d9498342b18aaa97974ac87cd3c68fd5bc90678c2.json"
  - ".sqlx/query-67548c84a432a8a3fc4b1da770f4fba29282314cae0933fc191f54b519220648.json"
  - ".sqlx/query-8dd1c5a77b6178a5b5378aa462c00edcbb4e00d28e4ad53db3eb66fafc20e337.json"
  - ".sqlx/query-b135b9523b42eab1c92a7d5cc4a425a6ce84d6f64b77cd1143d6a5ec4a3bd920.json"
  - ".sqlx/query-b792e97d62ad9366fb8d741745928f058306782e77dfc87af9ac77ea676a5692.json"
  - ".sqlx/query-cae308981be4bbd27dda7caa4ea5d737cc7c5a3215e01254f933a7acff92d3e4.json"
  - ".sqlx/query-df1f1d15d442789a5b9c81cdddf44d88d5748499cc48865023ddc1ff1587d0f6.json"
  - ".sqlx/query-e313cb4b4f14331990417320890f6d1dcc9f4743dc4842edf3e3edd024678fce.json"
  - ".sqlx/query-e9e07eb22736f0e8855bc323cd978ad9132a45423ffd00ea0af27e6f191dfe95.json"
  - ".sqlx/query-ee6275a42ff3150baf5cb1005548873c59f37658461064f986c0cd6369aa6119.json"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/access.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/access.sql"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/pagination.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/sorting.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test/sorting.sql"
severity: user-facing
source: backfilled
---

# fix(soup): group by query performance

[#6352](https://github.com/macro-inc/macro/pull/6352), merged 2026-09-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Local synthetic benchmarks: selective tasks improved 11.60 → 3.17 ms; broad mixed queries 176.78 → 60.63 ms. These aren’t production endpoint timings.

The new query’s estimated cost is ~181× lower: 311,279 → 1,723. Both returned 28 rows.

What improved: Old enumerates access through 4,895 channels, builds 6,378 accessible items, then filters tasks. New filters first and performs entity-index access checks for just 76 candidates. The redundant candidate sort is also gone.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

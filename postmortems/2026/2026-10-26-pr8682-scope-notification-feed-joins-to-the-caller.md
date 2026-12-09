---
pr: 8682
title: "fix(soup): scope notification feed joins to the caller"
date: 2026-10-26
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/notified/query.sql"
  - "crates/soup/src/outbound/pg_soup_repo/notified/test/explain.rs"
severity: user-facing
source: enriched
---

# fix(soup): scope notification feed joins to the caller

[#8682](https://github.com/macro-inc/macro/pull/8682), merged 2026-10-26.

## Symptom

A notified-feed query took 62.4 seconds to return 100 entities during a development replica incident.

## Root cause

The unfenced join in `notified/query.sql` let the planner scan unrelated notifications and probe `user_notification` before applying the caller filter.

## Fix

`crates/soup/src/outbound/pg_soup_repo/notified/query.sql` drives the join from the caller's live rows with a lateral primary-key lookup and an `OFFSET 0` fence. Latest-notification aggregation and cursor ordering are preserved.

## How it was found

The query plan showed about 80,825 notifications scanned and the same number of join lookups.

## Prevention

`crates/soup/src/outbound/pg_soup_repo/notified/test/explain.rs` adds unrelated notifications and compares ordered results from the alternative joins.

## Prior art

None found.

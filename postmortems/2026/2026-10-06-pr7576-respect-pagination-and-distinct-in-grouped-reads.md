---
pr: 7576
title: "fix(database-sql): respect pagination and DISTINCT in grouped reads"
date: 2026-10-06
area: "database-sql"
crates:
  - "database_sql"
paths:
  - "crates/database_sql/src/fold.rs"
  - "crates/database_sql/src/fold/test.rs"
severity: user-facing
source: enriched
---

# fix(database-sql): respect pagination and DISTINCT in grouped reads

[#7576](https://github.com/macro-inc/macro/pull/7576), merged 2026-10-06.

## Symptom

Grouped reads ignored pagination on server-grouped bins and could return duplicate aggregate rows for DISTINCT.

## Root cause

In `database_sql/src/fold.rs`, the grouped fold paths did not consistently apply the result window, and aggregate rows were not deduplicated before the window.

## Fix

Apply the shared window to server-grouped results and deduplicate projected aggregate cells before limit and offset in `fold_joined`.

## How it was found

_not recorded_

## Prevention

Add grouped pagination and DISTINCT regressions in `crates/database_sql/src/fold/test.rs`.

## Prior art

None found.

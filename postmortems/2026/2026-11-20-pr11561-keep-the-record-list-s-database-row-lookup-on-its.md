---
pr: 11561
title: "fix(crm): keep the record list's database-row lookup on its index"
date: 2026-11-20
area: "crm"
crates:
  - "soup"
paths:
  - ".sqlx/query-142b60cd73eeaf15d6283f24e8bd949299c94afa99d84dc155b5fab6246a93ff.json"
  - ".sqlx/query-d3e37819479687159b0cec58627d80eb8be15f5f36590a2bf7a7505c6031cab3.json"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/crm_association.rs"
severity: user-facing
source: backfilled
---

# fix(crm): keep the record list's database-row lookup on its index

[#11561](https://github.com/macro-inc/macro/pull/11561), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A CRM record's Tasks, Files and Calls lists and its References panel read the items linked to the record through one statement, under a 15 s timeout. Its arm for database row cells was a plain join chain, so the planner chose where to start. It could start from the wrong end: read every entity definition, then all of their cells, and compare each cell with every requested record. It did that from about 500 records with fresh statistics, which is a company with that many contacts, and for a single record once statistics were stale. The statement then ran into its timeout and the list failed to load.

## Fix

```
before   records ⋈ row cells ⋈ definitions ⋈ rows ⋈ columns        the planner picks the order
after    for each record ──fence──▶ its cells, through idx_ep_database_row_references_gin
                           └─fence──▶ per matched cell: definition, row and column, each by key
```

Each fence is an `OFFSET 0`, which keeps the planner from merging the subquery into the join around it. The first makes every record probe the index. The second keeps the three checks as lookups per matched cell, so they cannot become a join over every definition, row or column either.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

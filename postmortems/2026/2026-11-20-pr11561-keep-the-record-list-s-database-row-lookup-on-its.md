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
source: enriched
---

# fix(crm): keep the record list's database-row lookup on its index

[#11561](https://github.com/macro-inc/macro/pull/11561), merged 2026-11-20.

## Symptom

A CRM record's related Tasks, Files, Calls, or References list could fail after the
15-second query timeout.

## Root cause

The database row arm of `property_edges` used a flattenable join chain. The planner
could start from all entity definitions and compare their cells against each requested
record.

## Fix

`crates/soup/src/outbound/pg_soup_repo/crm_association.rs` fences the indexed row-cell
lookup per record and the definition, row, and column checks per matching cell. The
query's SQLx metadata is regenerated.

## How it was found

The query plan reproduced the costly join with about 500 records under fresh statistics
and with one record under stale statistics.

## Prevention

No new regression test added.

## Prior art

None found.

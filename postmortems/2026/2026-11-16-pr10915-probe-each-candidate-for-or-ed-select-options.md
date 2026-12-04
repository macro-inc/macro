---
pr: 10915
title: "fix(soup): probe each candidate for OR'ed select options"
date: 2026-11-16
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/property_filter.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/property_filter/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/test/option_filter.rs"
severity: user-facing
source: enriched
---

# fix(soup): probe each candidate for OR'ed select options

[#10915](https://github.com/macro-inc/macro/pull/10915), merged 2026-11-16.

## Symptom

Filtering a broad Tasks list by its default ORed status options became slower, especially with a cold cache.

## Root cause

The consolidated option predicate became a semi-join. PostgreSQL began from status matches across all entities and checked subtype and access afterward.

## Fix

`property_filter.rs` adds `PER_CANDIDATE` to the combined-option subquery in `option_membership_predicate`. The planner keeps each status lookup scoped to the candidate's property row.

## How it was found

Warm and cold query plans on a production-sized database copy showed the status scan outside the candidate subplan.

## Prevention

`crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/property_filter/test.rs` checks SQL shape. `crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/test/option_filter.rs` checks the broad Tasks plan.

## Prior art

- [#10835](https://github.com/macro-inc/macro/pull/10835): Consolidated the ORed options into a single existence check.

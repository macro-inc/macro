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
source: backfilled
---

# fix(soup): probe each candidate for OR'ed select options

[#10915](https://github.com/macro-inc/macro/pull/10915), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

#10835 turned OR'ed select options of one property into a single
`EXISTS (… ?| ARRAY[…]::text[])`. Unlike the OR of one `EXISTS` per option it
replaced, a single `EXISTS` can be pulled up into a semi-join. On the Tasks
view (every task the caller can see, filtered by its three default statuses)
Postgres now starts from the status index's matches across every entity
(estimated ~40× too few), then checks each row's sub-type and access. Warm,
that is several times slower; cold, it reads every matching task in the
database.

## Fix

- `option_membership_predicate` ends the `?|` subquery with `OFFSET 0`
  (`PER_CANDIDATE`) on every arm, whatever the `PropertyProbe`, so it stays a
  probe of each candidate's own property row. Single options (`?`), `@>`
  matches and entity-reference membership render as before.
- `ored_statuses_probe_each_task_of_a_broad_list` explains a broad Tasks
  query and fails if a status scan leaves its subplan (checked by removing
  the fence: it and five SQL-shape tests fail).
- `crates/soup/AGENTS.md` records why the fence stays.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

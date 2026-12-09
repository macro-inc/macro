---
pr: 4990
title: "fix(soup): scope property groups to canonical entity types"
date: 2026-07-17
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
severity: user-facing
source: enriched
---

# fix(soup): scope property groups to canonical entity types

[#4990](https://github.com/macro-inc/macro/pull/4990), merged 2026-07-17.

## Symptom

The same task could appear in multiple Soup property groups with different statuses.

## Root cause

The grouping join matched the entity ID but could accept both `DOCUMENT` and `TASK` property assignments for the same underlying document.

## Fix

`expanded/dynamic.rs` derives the canonical property entity type for each row. `grouping.rs` joins property assignments by that type and entity ID.

## How it was found

_not recorded_

## Prevention

`crates/soup/src/outbound/pg_soup_repo/grouping/test.rs` adds `property_grouping_uses_canonical_task_entity_type`.

## Prior art

None found.

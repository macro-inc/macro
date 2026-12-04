---
pr: 298
title: "fix(soup): project parent filter"
date: 2025-11-21
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): project parent filter

[#298](https://github.com/macro-inc/macro/pull/298), merged 2025-11-21.

## Symptom

The expanded Soup project filter returned the selected project itself and could omit child projects.

## Root cause

In `soup/src/outbound/pg_soup_repo/expanded/dynamic.rs`, `build_project_filter` compared the input ID with `p.id`.

## Fix

The expanded query now compares the input with `p.parentId`. That comparison selects child projects of the requested parent.

## How it was found

_not recorded_

## Prevention

In `soup/src/outbound/pg_soup_repo/expanded/tests.rs`, `test_filter_by_project_ids` expects the child of the selected project, and `test_combined_entity_filters` expects zero projects for a parent with no children.

## Prior art

None found.

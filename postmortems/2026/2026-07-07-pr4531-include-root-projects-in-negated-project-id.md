---
pr: 4531
title: "fix(soup): include root projects in negated project-id filters"
date: 2026-07-07
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): include root projects in negated project-id filters

[#4531](https://github.com/macro-inc/macro/pull/4531), merged 2026-07-07.

## Symptom

The folders list did not show root-level projects.

## Root cause

In `pg_soup_repo/expanded/dynamic.rs`, the folder filter negated a comparison against the nullable `parentId`. SQL yields unknown for the comparison and its negation when the parent is null.

## Fix

Use `nullable_eq` to make equality false for null values before negation. Apply it to project parents and document and chat project IDs.

## How it was found

_not recorded_

## Prevention

Add `test_negated_project_id_filter_includes_root_projects` in `pg_soup_repo/expanded/tests.rs` for root and nested projects, including access filtering.

## Prior art

None found.

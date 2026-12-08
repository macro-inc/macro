---
pr: 1366
title: "fix(soup): Improve dynamic query performance"
date: 2026-02-05
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/fixtures/dynamic_query_exhaustive.sql"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): Improve dynamic query performance

[#1366](https://github.com/macro-inc/macro/pull/1366), merged 2026-02-05.

## Symptom

The dynamic soup query took around 650 ms for a large account. Pagination also needed deterministic ordering when sort timestamps matched.

## Root cause

`expanded_dynamic_cursor_soup` in `expanded/dynamic.rs` joined full row details before limiting the result and used `updated_at` as its secondary sort column.

## Fix

Introduce a `TopItems` CTE that applies cursor and frecency conditions, sorts, and limits candidates before joining detail columns. Use `id` as the secondary order key to break ties. The PR body reports around 130 ms after the change.

## How it was found

The PR body records the before and after query timings.

## Prevention

Add `dynamic_query_exhaustive.sql` as a fixture and exercise the dynamic query in `rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs`, including `test_dyn_sort_updated_at`.

## Prior art

- [#1362](https://github.com/macro-inc/macro/pull/1362): applied the same early candidate selection and deterministic ordering to the generic cursor soup query.

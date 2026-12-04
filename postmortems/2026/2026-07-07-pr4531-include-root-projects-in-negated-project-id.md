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
source: backfilled
---

# fix(soup): include root projects in negated project-id filters

[#4531](https://github.com/macro-inc/macro/pull/4531), merged 2026-07-07.

## Symptom

Root-level projects never show up in the folders soup view. The frontend's "all folders" filter (`_isFolder`) sends `pf: {"!": {"l": {"pid": "00000000-0000-0000-0000-000000000000"}}}`, which the expanded soup query builder compiles to:

```sql
NOT p."parentId" = '00000000-0000-0000-0000-000000000000'
```

Root projects have `parentId = NULL`, and under SQL three-valued logic `NULL = '<uuid>'` is UNKNOWN, so `NOT UNKNOWN` is still UNKNOWN and the row is silently dropped by the WHERE clause. The filter effectively returned only sub-projects.

## Root cause

_not recorded_

## Fix

Add a `nullable_eq()` helper in `expanded/dynamic.rs` that renders equality on nullable columns as:

```sql
(col = '<uuid>' AND col IS NOT NULL)
```

This evaluates to FALSE (not UNKNOWN) on NULL, so negation includes NULL rows — equivalent to `IS DISTINCT FROM`, but it keeps the bare `=` conjunct so the planner can still use an index for the common positive "children of project X" case.

Applied to the three literals with the same hazard:

- `ProjectLiteral::ProjectId` → `p."parentId"` (the reported bug)
- `DocumentLiteral::ProjectId` → `d."projectId"` (negated "not in project X" was dropping root-level documents)
- `ChatLiteral::ProjectId` → `c."projectId"` (same for chats)

The grouped soup endpoint shares these builders. The frecency query builder is unaffected — it renders these literals as `entity_id IN (subquery)` where `entity_id` is non-null, so its negation was already NULL-safe. The unexpanded path has no AST filter builder.

## How it was found

_not recorded_

## Prevention

Added `test_negated_project_id_filter_includes_root_projects`, which mirrors the exact folders-view request (nil-id excludes for docs/chats, negated nil `pid` for projects) and asserts the fixture's root projects come back alongside nested ones, while a no-access root stays excluded by access control.

## Prior art

_not recorded_

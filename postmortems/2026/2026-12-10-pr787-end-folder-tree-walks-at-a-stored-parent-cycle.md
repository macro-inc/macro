---
pr: 787
title: "fix(projects): end folder tree walks at a stored parent cycle"
date: 2026-12-10
area: "projects"
crates:
  - "entity_access_db_utils"
  - "macro_db_client"
  - "folder_outbound"
paths:
  - "crates/entities/access/entity_access_db_utils/src/lib.rs"
  - "crates/entities/access/entity_access_db_utils/src/test.rs"
  - "crates/entities/access/entity_access_db_utils/src/test/cycles.rs"
  - "crates/macro_db/macro_db_client/src/projects/get_project/get_sub_items.rs"
  - "crates/macro_db/macro_db_client/src/projects/get_project/get_sub_items/test.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/delete.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/revert_delete.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/tests.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/tests/cycles.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/tree.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/upload_folder.rs"
  - "rules/ast-grep/rust-folder-walk-ends-on-cycle.yml"
  - "rules/ast-grep-tests/rust-folder-walk-ends-on-cycle-test.yml"
  - "postmortems/2026/2026-12-10-pr787-end-folder-tree-walks-at-a-stored-parent-cycle.md"
severity: user-facing
source: written
---

# fix(projects): end folder tree walks at a stored parent cycle

[#787](https://github.com/macro-inc/macro-internal/pull/787).

## Symptom

If `"Project"."parentId"` held a cycle, trashing, restoring, purging or
finishing an upload of a folder in it, listing its tree or nested items, and
granting or revoking access through it ran until the statement timed out,
some while holding row locks or the team-share guard. The folder tree listing
returned the same folders over and over up to its limit.

## Root cause

Each of these is a recursive CTE over `"parentId"` whose recursive term was
joined with `UNION ALL` and had no depth bound or visited check. That is only
safe on a tree. Writers checked for a cycle before moving a folder, but two
concurrent moves could each pass the check and store one, and a cycle stored
that way stays after MacroDB starts refusing new ones.

## Fix

Walks whose rows are fixed per folder now use `UNION`, which drops a row the
walk has already produced, so it ends after visiting each folder once:
`get_nested_project_entities`, `walk_up_project_tree`,
`walk_up_all_project_ancestors`, `bulk_get_all_sub_project_ids`, trash, purge,
restore and `mark_projects_uploaded`. `get_project_tree` carries a depth, so
`UNION` cannot dedupe it; it now stops at its start folder, which is the only
way a walk down re-enters a cycle, since each folder has one parent.

## How it was found

Code reading while closing the race that stores a cycle.

## Prevention

Each changed walk has a test that stores a cycle with triggers disabled and
runs under a statement timeout; with `UNION ALL` restored they time out or, for
the tree, return repeated folders. The `rust-folder-walk-ends-on-cycle`
ast-grep rule refuses a recursive `"parentId"` walk joined with `UNION ALL`,
or with `UNION` while it grows a depth or path column, unless its recursive
term is bounded by depth or stops at its start, or it uses `CYCLE`.

## Prior art

None found. Searched postmortems and merged PRs for cycle, recursive,
`parentId`, `UNION ALL`, `recursively_nested` and "into its own sub".

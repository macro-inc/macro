---
pr: 754
title: "fix(projects): limit folder nesting depth"
date: 2026-12-10
area: "projects"
crates:
  - "macro_db_client"
  - "folder_core"
  - "folder_inbound"
  - "folder_outbound"
  - "project_outbound"
  - "source_items"
paths:
  - "crates/macro_db/macro_db_client/migrations/20261210195110_project_nesting_limit.sql"
  - "crates/projects/folder/AGENTS.md"
  - "crates/projects/folder/core/src/entity_mutation.rs"
  - "crates/projects/folder/core/src/models.rs"
  - "crates/projects/folder/core/src/ports.rs"
  - "crates/projects/folder/core/src/service.rs"
  - "crates/projects/folder/core/src/service/tests.rs"
  - "crates/projects/folder/inbound/src/axum_router.rs"
  - "crates/projects/folder/inbound/src/toolset/create_project.rs"
  - "crates/projects/folder/outbound/src/duplicate_test.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/tests.rs"
  - "crates/projects/folder/outbound/src/pg_project_repo/tests/nesting.rs"
  - "crates/projects/project/outbound/src/pg_initiative_repo.rs"
  - "crates/projects/project/outbound/src/pg_initiative_repo/create.rs"
  - "crates/projects/project/outbound/src/pg_initiative_repo/test/project_folder.rs"
  - "crates/search/source_items/src/test/fuzz.rs"
severity: user-facing
source: written
---

# fix(projects): limit folder nesting depth

[#754](https://github.com/macro-inc/macro-internal/pull/754).

## Symptom

Folders could nest without limit. Queries that walk a folder's ancestors or
descendants grow with its depth, so a very deep tree made them slow for every
reader of it.

## Root cause

Nothing checked depth when a folder was created, moved, uploaded or filed
under a project, and the move's cycle check ran in its own transaction before
the write, so two concurrent moves could each pass it and nest two folders
into each other. Walks over `"parentId"` that use `UNION ALL` never end on such
a cycle. Bulk upload also built its in-memory tree from client paths of any
length.

## Fix

A MacroDB trigger on every `"parentId"` write refuses a folder deeper than 100
or a move into its own subtree, while still letting an existing deeper tree
move up. Repositories map its constraints to `NestingTooDeep` and
`RecursiveNesting`. A folder move now takes the team-share guard before it
writes the parent, so the trigger sees every earlier move committed. Folder
and project-folder moves no longer run their own uncapped cycle queries, which
would loop on a cycle stored earlier while holding that guard, and a move to
the folder's current parent is no move, so it skips the guard and the filing
walk the trigger doesn't run behind. Upload refuses a path of more than 100
folders before building the tree.

## How it was found

Code review of the folder tree queries.

## Prevention

`folder_outbound`'s `tests/nesting.rs` covers create, move and upload at the
limit, moves of an already-deep tree, concurrent moves (it fails without the
guard), and moves around a cycle stored before the trigger, including a scoped
session's move to the current parent (each hangs on the old code).
`project_outbound` covers a project move whose backing folder is in a stored
cycle. `folder_core` tests cover the upload pre-check and the no-op move.

## Prior art

- [#7617](https://github.com/macro-inc/macro/pull/7617) `postmortems/2026/2026-10-29-pr7617-bound-sql-expression-stack-depth.md`: bound nesting at the input, before anything recurses over it.

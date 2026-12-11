# projects

Projects (folders for documents and other entities): hierarchy, sharing and
team-share policy, soft delete, restore and purge, duplication, and bulk
upload into a project tree. Generic access is `crates/entities/access/entity_access`;
property values are `crates/databases/properties`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Trash, restore and purge write the whole tree in one transaction on their
  own task, so a dropped request can't cancel one partway or skip a purge's
  document cleanup after commit. Databases and forms return to the root
  (`FiledItemsUnfiler`) rather than being trashed.
- Duplication is capped (`MAX_PROJECT_DUPLICATE_ENTRIES`) and all-or-nothing;
  email threads stay with the source (they are linked, not owned).
- Bulk upload's `internal_upload_router` is mounted only on DSS's internal
  router (32 MiB body limit); user-facing `/projects/upload` keeps 2 MiB.
- Share changes from a scoped agent session are refused (`refuse_sharing` in
  `edit_project.rs`); a new sharing field joins that check. Filing a folder
  under another calls `project_grants::refuse_filing_in` in the transaction
  writing `parentId`.
- Folder imports create each folder with
  `ProjectService::create_project_dated_by_contents` (parent untouched) and
  pass an exact `InitialLinkShare` for personal imports;
  `folder_has_explicit_grant` and `folder_has_team_edit_grant` let them reuse
  shared folders without adding access.
- `ProjectLifecycleReads` answers existence and trash facts independent of
  viewer permissions; never use it to authorize.
- Folders nest at most `MAX_FOLDER_DEPTH` (100) deep. MacroDB's
  `project_check_nesting` triggers refuse a deeper folder or a cycle on every
  `"parentId"` write (constraints `project_nesting_depth` and
  `project_parent_cycle`; map both to typed errors) and let an already-deep tree
  move up. Every move takes the team-share guard before writing `"parentId"`,
  so concurrent moves cannot combine into a cycle or a too-deep tree; walk the
  tree under that guard only with a cap, since an older cycle may be stored.
- Backing folders (`"Project".initiative_id IS NOT NULL`) reject direct
  trash/purge/duplicate (lifecycle flows through `initiative`), sync rename and
  reparent with cycle checks, and respect `entity_access_inheritance_override`
  during grant propagation and moves.
- A recursive walk over `"parentId"` must end even if a cycle is stored:
  `UNION` when rows are fixed per folder, otherwise stop at the start folder
  or bound the depth (ast-grep `rust-folder-walk-ends-on-cycle`).

## Checks

- `cargo test -p folder_core -p folder_inbound -p folder_outbound` (`SQLX_OFFLINE` unset; local MacroDB).

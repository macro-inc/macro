# crates/projects

Projects and folders: `project` (the product's projects: named groups of tasks) and its description surface, `folder` (folder organization in Drive), task deduplication, and task and project templates.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Gotchas
- Derive child-task completion from a valid selected Status option's stored completed category; preserve canceled and unresolved tasks as not completed.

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

Crates: [`folder`](folder/AGENTS.md), [`initiative_description`](initiative_description/AGENTS.md), [`project`](project/AGENTS.md), [`tasks/task_date_firings`](tasks/task_date_firings/AGENTS.md), [`tasks/task_dedup`](tasks/task_dedup/AGENTS.md), [`templates/entity_templates`](templates/entity_templates/AGENTS.md), [`templates/project_templates`](templates/project_templates/AGENTS.md), [`templates/task_templates`](templates/task_templates/AGENTS.md), [`time_tracking`](time_tracking/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).

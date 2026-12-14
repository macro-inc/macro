# import_asana

Read-only Asana workspace inventory through the user's Pipedream Asana
connection, for the reviewed importer in `crates/importers/import` (`ImportFromAsana`).
Planning, approval and writes belong to `import`; credentials to `connectors`.
Check: `just rust-test -p import_asana`.

## Gotchas

- Never accept request paths from callers: every read is an `AsanaRead` GET on
  `https://app.asana.com/api/1.0` with `limit=100` and only the `opt_fields`
  the mapping uses. Pagination follows `next_page.offset` to the end and
  rejects a repeated offset instead of truncating. Asana gids are global.
- Before `enable-asana-import` flips, confirm on a real account that the
  Pipedream grant has `workspaces:read`, `users:read`, `projects:read`,
  `tasks:read`, `stories:read` and `project_sections:read`, and that
  `memberships.section.name` comes back; the stand-in does not prove it.
- A 401 anywhere fails the import as lost access; a 403 on the member list
  degrades to unassigned tasks with a warning.
- A field the mapping needs and did not get is counted, never read as empty:
  missing `num_subtasks` still lists subtasks, a task without memberships stays
  in the listing project, a membership without a named `section` is not
  unsectioned, and a nameless team becomes "Untitled Asana team". Detail-only
  fields fall back silently. Warnings carry kinds, counts and gids only.
- A task deleted mid-read is a counted loss keeping what was read; a 404 on a
  required listing fails the import, as does an unreadable workspace or
  project listing.
- `due_at` keeps its timestamp in details; its UTC date becomes Due (counted).
- Requests are paced per user and app in one process (400 ms); other replicas
  and token consumers are not coordinated. A 429's `Retry-After` holds queued
  reads too.
- Mapping: teams (or the workspace) and projects are groups; tasks and
  subtasks are issues; the home project's section is the status, `completed`
  its category; `comment_added` stories are comments; tags are labels. A task in
  several projects is imported once, under the smallest gid. Custom field
  values, dependencies, attachments and project-less tasks are skipped with
  counts.
- A connection through a source that serves Asana's MCP server only (a
  `direct` catalog row, or a Connect provider without the REST API) gives no
  API access: the reader reports it as not connected.

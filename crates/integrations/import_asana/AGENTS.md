# import_asana

## What it is

Read-only Asana workspace inventory over Asana's REST API, through the user's
Pipedream Asana connection. Used by the reviewed workspace importer in
`crates/integrations/import` (`ImportFromAsana`).

## Start here

- `import_tracker::domain::model`: the typed inventory and read port this crate implements.
- `src/client.rs`: the closed `AsanaRead` enum, pagination and the
  mapping into the tracker inventory.
- `src/client/fixtures/`: response fixtures, each naming the
  developers.asana.com reference page its shape comes from.

## Boundaries

Provider adapters read only. Planning, authorization, approval and writes to
Macro belong to `import`; credentials belong to `connectors`.

## Checks

- `cargo test -p import_asana`

## Gotchas

Never accept arbitrary request paths from callers: every read is an
`AsanaRead` GET on `https://app.asana.com/api/1.0`, with `limit=100` and only
the `opt_fields` the mapping uses. Pagination follows `next_page.offset` to the
end and rejects an offset that repeats instead of truncating a workspace.
Asana gids are global, so ids are not namespaced by workspace.

Required Asana scopes, a prerequisite for turning `enable-asana-import` on:
`workspaces:read`, `users:read`, `projects:read`, `tasks:read` and
`stories:read` (https://developers.asana.com/docs/oauth-scopes), plus
`project_sections:read`: the task schema requires `projects:read` and
`project_sections:read` for `memberships`, which carries each task's section
(its status).
Confirm what Pipedream's managed Asana grant authorizes, and that
`memberships.section.name` comes back, on a real account before the flag
flips; the stand-in does not prove it. A 401 anywhere fails the import as
lost access; a 403 on the member list degrades to unassigned tasks with a
warning (a guest, or a grant without `users:read`).

A field the mapping depends on and did not get is counted, never read as
empty: a task without `num_subtasks` still has its subtasks listed, one
without memberships stays in the project that listed it, a membership without
`section` (or a section without its name) is not an unsectioned task, and a
team without its name keeps its projects under "Untitled Asana team". Fields
that only fill details (`resource_subtype`, `permalink_url`, a custom field's
`display_value`) fall back silently. Warnings carry kinds, counts and gids
only. A task deleted mid-read is a counted loss that keeps what was read of
its comments or subtasks; a 404 on a required listing still fails the import,
and a workspace or project listing where nothing could be read fails it too.
A deadline is `due_on` (a date) or `due_at` (a UTC time): a time keeps its
timestamp in the task's details, its UTC date becomes the Due property, and
it is counted. Requests are paced per user and app in one process (400 ms
apart); other replicas and other consumers of the same Asana token are not
coordinated, and a 429's `Retry-After` holds reads already waiting too.

Mapping: teams (or the workspace, for a project without a team) and projects
are groups; tasks and subtasks are issues; the section of a task's home
project is its status and `completed` its status category; `comment_added` stories are
comments; tags are labels; the assignee's email comes from the workspace's
user list. A task in several projects is imported once, under the project
with the smallest gid. Custom field values, dependencies, attachments and tasks
in no project are not imported; the inventory warns with counts only.
Asana only works here while `asana` is not in `mcp_overlays`: an overlaid app
gives no API access, so the reader reports it as not connected.

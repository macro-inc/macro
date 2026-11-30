# import_clickup

## What it is

Read-only ClickUp workspace inventory for the reviewed workspace importer in
`crates/import` (`ImportFromClickup`). It reads ClickUp API v2 through the
user's Pipedream ClickUp grant (`import_tracker`'s `Connections`, app slug
`clickup`).

## How it works

`GET /v2/team` lists the Workspaces the grant may read and their members.
For each: its Spaces, each Space's Folders (subfolders included) and their
Lists, its folderless Lists, then every List's tasks page by page with their
comments. Workspace, Space, Folder and List become tracker groups (ids
prefixed `workspace:`, `space:`, `folder:`, `list:`); tasks become issues
in their home List.

## Start here

- `SPEC.md`: every request, parameter, paging rule and field, with the
  reference page it follows.
- `src/outbound/client.rs`: `ClickupRead` (the closed set of GETs) and the
  inventory walk.
- `src/outbound/client/wire.rs`: the response shapes.

## Boundaries

Provider adapters read only. Planning, authorization, approval and writes to
Macro belong to `import`; credentials belong to `connectors`.

## Checks

- `cargo test -p import_clickup`

## Gotchas

- Every read is a GET from `ClickupRead`; never build a URL elsewhere or
  accept one from a caller. The exhaustive test fails on a new variant until
  it is classified.
- Paging is complete or an error: tasks stop on `last_page` or an empty
  page, comments on a page shorter than 25; a repeated task page or comment
  cursor fails the read instead of looping or truncating.
- Requests are paced at 100 a minute per account (ClickUp's lowest plan
  limit) and a window with `X-RateLimit-Remaining: 0` holds the account until
  `X-RateLimit-Reset` (Unix seconds). 401/403 keep only a typed reason from
  ClickUp's documented `OAUTH_*` codes.
- Fixtures named `DOCS_*` are the reference's own examples, not captures; no
  real ClickUp response has been read yet.

# import_clickup

Read-only ClickUp API v2 inventory for `crates/importers/import`'s reviewed workspace
importer, through the user's Pipedream ClickUp grant. Workspaces, Spaces,
Folders and Lists become tracker groups (ids prefixed `workspace:`, `space:`,
`folder:`, `list:`); tasks become issues in their home List. `SPEC.md` lists
every request, paging rule and field with the reference page it follows.

## Gotchas

- Every read is a GET from `ClickupRead`; never build a URL elsewhere or
  accept one from a caller. The exhaustive test fails on a new variant until
  it is classified.
- Paging is complete or an error: tasks stop on `last_page` or an empty page,
  comments on a page shorter than 25. Page identity comes from row ids and the
  comment cursor from the last raw row, read apart from content; a repeated
  task page or comment cursor fails the read instead of looping.
- Requests are paced at 100 a minute per account (ClickUp's lowest plan limit);
  a window with `X-RateLimit-Remaining: 0` holds the account until
  `X-RateLimit-Reset` (Unix seconds). 401/403 keep only a typed reason from the
  answer's `ECODE`; errors never carry ClickUp's text.
- `DOCS_*` fixtures are the reference's own examples and `SYNTHETIC_*` ones are
  written for a test; none is a capture, and no real ClickUp response has been
  read yet.

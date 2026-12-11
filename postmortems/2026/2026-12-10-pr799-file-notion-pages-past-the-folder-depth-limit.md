---
pr: 799
title: "fix(import): file Notion pages past the folder depth limit in the folder above"
date: 2026-12-10
area: "import"
crates:
  - "agent_tools"
  - "import_core"
  - "import_outbound"
paths:
  - "crates/ai/primitives/agent_tools/src/import_workspace.rs"
  - "crates/ai/primitives/agent_tools/src/tool_context/test/import_link_access.rs"
  - "crates/ai/primitives/agent_tools/src/tool_context/test/import_link_access/depth.rs"
  - "crates/importers/import/core/src/models/notion_loss/notices.rs"
  - "crates/importers/import/core/src/ports.rs"
  - "crates/importers/import/core/src/service/notion_workspace.rs"
  - "crates/importers/import/core/src/service/notion_workspace/report/test.rs"
  - "crates/importers/import/core/src/service/notion_workspace/reserve.rs"
  - "crates/importers/import/core/src/service/notion_workspace/reserve/failure.rs"
  - "crates/importers/import/core/src/service/notion_workspace/write.rs"
  - "crates/importers/import/core/src/service/notion_workspace/write/test.rs"
  - "crates/importers/import/outbound/src/pg_import_repo/workspace_run_test/folders.rs"
  - "crates/importers/import/outbound/src/pg_import_repo/workspace_run_test/writer.rs"
  - "postmortems/2026/2026-12-10-pr799-file-notion-pages-past-the-folder-depth-limit.md"
severity: user-facing
source: written
---

# fix(import): file Notion pages past the folder depth limit in the folder above

[#799](https://github.com/macro-inc/macro-internal/pull/799).

## Symptom

Once folders were limited to 100 levels, a Notion workspace import whose pages
nest deeper than that would fail as a whole with "the import folder is
inaccessible", and every retry would fail the same way.

## Root cause

The Notion import makes a folder for each page with something under it, one
level per page below its "Notion" root, with no bound on depth. The importer's
`create_folder` mapped every folder service error, including the new
`NestingTooDeep`, to `FolderUnavailable`, which the import treats as a
retryable access failure for the whole run.

## Fix

`create_folder` maps `NestingTooDeep` to a new `FolderTooDeep` failure. The
folder layout stops page folders two levels short of the limit, leaving room
for the task or row-page folder made inside the deepest; a deeper branch is
filed in the folder of the page above it, and the report says so on the page
where it was cut. When the user moved the import's root deeper, a folder
refused at write time is flattened the same way. A task or row-page folder
still refused after that fails with text that says to move the import's
folders up, not to check access.

## How it was found

Review of the folder nesting limit, which listed the importer's error mapping
as a caller that would misreport the new refusal.

## Prevention

The fake import writer now refuses folders past the limit, so the workspace
write tests fail on any plan that nests too deep. New tests cover a chain one
page deeper than the limit, a root moved near the limit (it fails without the
write-time fallback), the layout cut, the failure text, and the real writer's
mapping of the database's refusal.

## Prior art

- [#754](https://github.com/macro-inc/macro-internal/pull/754) `postmortems/2026/2026-12-10-pr754-limit-folder-nesting-depth.md`: added the limit this import now stays under.
- [#8739](https://github.com/macro-inc/macro/pull/8739) `postmortems/2026/2026-10-24-pr8739-keep-long-filters-under-the-server-s-depth-limit.md`: shape the client's output to fit the server's depth limit instead of failing on it.

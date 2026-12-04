---
pr: 11317
title: "fix(import): keep personal workspace imports owner-only"
date: 2026-11-20
area: "import"
crates:
  - "ai_tools"
  - "documents"
  - "import"
  - "initiative"
  - "macro_db_client"
  - "models_permissions"
  - "projects"
paths:
  - ".sqlx/query-00cd78bc3f6e10df7be17d2b4e264ac204e30c6f057957bac33eeab056a4694c.json"
  - ".sqlx/query-31e9258e1aec241716b1ed7a856a64a1a412dbb5f55a54b5aa270529ce99faaa.json"
  - ".sqlx/query-43dc43a536a363fb2fac894506d2a46416a4a4fbdcbb28dd8712a0be322995e1.json"
  - ".sqlx/query-4b3a215f3157f76828cf12a840291533f3e90a90415beb30ffbb9a91efd722c7.json"
  - ".sqlx/query-57b7102055af34c844d2afed585f88e55964fd594727b7cd1bcad735002934bc.json"
  - ".sqlx/query-61083a60037fbb286e92f9f232383248fc584551d45d5ac67146effbc1a7abc3.json"
  - ".sqlx/query-654990436d248728c9ff2b799db33700333f719525b31be914c8bd9642287367.json"
  - ".sqlx/query-681215cae122b7bd95aeadf2f0acf628273ab7b93e4aa0c82ed0fccc6b82a5a1.json"
  - ".sqlx/query-7db95ce6347f3eac0085a395b8cae1c4782323bc33d2da0f53a834d107fe0262.json"
  - ".sqlx/query-816f8942af1fc918d23ae78f4e7f8c15f0616afcc68915bb396e6e42229a0a2c.json"
  - ".sqlx/query-98b25c740724de98970302163a663a9b613ce7388ab852b5fd02f662fcf8bba3.json"
  - ".sqlx/query-a15ba4e66d40684db804de4b1b0be8ee2313a2b81315ec08603e35c350653d81.json"
  - ".sqlx/query-ab08232ae034209729a41bb1f981e399d8b50a8ec9329f849dea1be7e6f93f52.json"
  - ".sqlx/query-b47f4c763b2238a34be6e2b7f44b1abf340b60ff24cb814241e241553c89118c.json"
  - ".sqlx/query-b4e5da0493950b2287b5a485eb5aeb432a9224220af852809741ec5b2a650fec.json"
  - ".sqlx/query-b78055a9f1dba6d976f7483a56eb4cf42c585fb743e044560557158b7049a1ad.json"
  - ".sqlx/query-ba22ddfde9ce9dd4cbbe6fded2652d7ca1665d2919c07a1d7f37624fe3d2584d.json"
  - ".sqlx/query-c52acfcc3172dd2eb4a9b0ac9b2922e80a6633a6f916708ac05acfa8e7b4a474.json"
  - ".sqlx/query-e715e1e952f22691ab6a990e8f85c49bd66a63560a1b9bb4184b3265001a1c45.json"
  - ".sqlx/query-e7510ccad34d34eee33a4c3b6d6d637968067625a965cb0dde90eb3d7b917cc6.json"
  - ".sqlx/query-ea437b84c8896ae22a60e236f738e5fd929274758c9a19d33c9ce370eb44dc20.json"
  - "Cargo.lock"
  - "crates/ai_tools/AGENTS.md"
  - "crates/ai_tools/Cargo.toml"
  - "crates/ai_tools/src/import_trackers.rs"
  - "crates/ai_tools/src/import_workspace.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/ai_tools/src/tool_context/test.rs"
  - "crates/ai_tools/src/tool_context/test/import_link_access.rs"
  - "crates/ai_tools/src/tool_context/test/import_link_access/host.rs"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/domain/models.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/domain/models.rs"
  - "crates/import/src/domain/models/notion_run.rs"
  - "crates/import/src/domain/ports.rs"
  - "crates/import/src/domain/service.rs"
  - "crates/import/src/domain/service/notion_workspace.rs"
  - "crates/import/src/domain/service/notion_workspace/object.rs"
  - "crates/import/src/domain/service/notion_workspace/personal.rs"
  - "crates/import/src/domain/service/notion_workspace/report.rs"
  - "crates/import/src/domain/service/notion_workspace/report/test.rs"
  - "crates/import/src/domain/service/notion_workspace/write.rs"
  - "crates/import/src/domain/service/notion_workspace/write/database.rs"
  - "crates/import/src/domain/service/notion_workspace/write/database/test.rs"
  - "crates/import/src/domain/service/notion_workspace/write/database/test/folders.rs"
  - "crates/import/src/domain/service/notion_workspace/write/database/test/store.rs"
  - "crates/import/src/domain/service/tracker_workspace.rs"
  - "crates/import/src/domain/service/workspace/events.rs"
  - "crates/import/src/domain/service/workspace/run/test.rs"
  - "crates/import/src/domain/service/workspace/run/test/dates.rs"
  - "crates/import/src/domain/service/workspace/run/test/folders.rs"
  - "crates/import/src/domain/service/workspace/run/test/reimport.rs"
  - "crates/import/src/domain/service/workspace/run/test/tracker.rs"
  - "crates/import/src/domain/service/workspace/run/test/writer.rs"
  - "crates/import/src/domain/service/workspace/scan/test.rs"
  - "crates/import/src/outbound/pg_import_repo.rs"
  - "crates/import/src/outbound/pg_import_repo/lifecycle.rs"
  - "crates/import/src/outbound/pg_import_repo/notion_run.rs"
  - "crates/import/src/outbound/pg_import_repo/notion_run/test.rs"
  - "crates/import/src/outbound/pg_import_repo/plan.rs"
  - "crates/import/src/outbound/pg_import_repo/plan/test.rs"
  - "crates/initiative/AGENTS.md"
  - "crates/initiative/src/domain/service.rs"
  - "crates/initiative/src/domain/service/test.rs"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261118010639_import_personal_mirror_state.sql"
  - "crates/models_permissions/AGENTS.md"
  - "crates/models_permissions/src/share_permission.rs"
  - "crates/projects/AGENTS.md"
  - "crates/projects/src/domain/ports.rs"
  - "crates/projects/src/domain/service.rs"
  - "crates/projects/src/domain/service/tests.rs"
  - "crates/projects/src/inbound/axum_router/tests.rs"
  - "crates/projects/src/outbound/pg_project_repo.rs"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: backfilled
---

# fix(import): keep personal workspace imports owner-only

[#11317](https://github.com/macro-inc/macro/pull/11317), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Personal workspace import verdicts omitted team grants but retained TEAM or PUBLIC link defaults, allowing teammates with a link to open and edit personal copies. Explicit grants on reused folders could also expose personal contents across runs.

## Fix

- Carry one `ImportVisibility` verdict through reviewed Notion pages, row bodies, tasks and folders, plus Linear/Jira tasks and projects. Personal writes start with link sharing off. Shared writes retain entity/team defaults even when the user has left the team since review; claims only control explicit team grants.
- Use the common `InitialLinkShare` type for imported document, folder and project creation. Ordinary creation keeps its defaults, and tracker task team grants remain deferred until enrichment succeeds. New Notion root folders start with link sharing off.
- Read explicit ancestor grants through Projects and redirect new personal copies to an owner-only `Notion (personal)` mirror. Persist the root and path identities across runs, check them before reuse, and serialize concurrent resolutions per user.
- Keep personal/mixed and shared structural folders separate. Reuse legacy folders already granted team Edit, preserve grants the user removed, and report new folder separations and personal relocations. Existing structural folders are not repaired or re-shared.
- Omit teammate assignees on Personal tasks before assignment can grant access. Persist typed TaskNotice ledger records by task ID, aggregate one count per source, and clear historical omission notices after a successful Shared retry. Notice writes leave source metadata unchanged. Shared retries restore assignees only on marked Notion tasks with that source's omission notice, preserving later assignments on other tasks; roster or assignment failures keep the source retryable.
- Reconcile deleted-copy recreation with notice retention and generation resets. Stale-link cleanup strips obsolete claim fields without overwriting a newer reviewed visibility.
- Cover actual writer/service/database creation and access, folder-link independence, two-run mirror reuse, concurrent resolutions, removed grants, mixed/all-shared folders, teamless verdicts and tracker enrichment ordering.
- A Shared re-review of an incomplete data source also shares its earlier rows and source-owned folders, including direct grants for source rows relocated into the personal mirror; unrelated personal items under a common parent remain private.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/projects/src/domain/service/tests.rs`
- `crates/projects/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_

---
pr: 11172
title: "fix(import): recreate deleted workspace copies"
date: 2026-11-18
area: "import"
crates:
  - "ai_tools"
  - "databases"
  - "documents"
  - "import"
  - "initiative"
  - "projects"
paths:
  - ".sqlx/query-2d0301bb1c57275cfcc91bcd5530f76a8b8f98ce007c781d45af5ad59fa7c982.json"
  - ".sqlx/query-3aea5e2b8e624adb65c45ae5127ef283177cab4822b78663376112da122fb516.json"
  - ".sqlx/query-49438ea7d5e99a272c4d8850c35c70321eff09ca9ceb08ef6dbbb16531765f7c.json"
  - ".sqlx/query-57b7102055af34c844d2afed585f88e55964fd594727b7cd1bcad735002934bc.json"
  - ".sqlx/query-61083a60037fbb286e92f9f232383248fc584551d45d5ac67146effbc1a7abc3.json"
  - ".sqlx/query-8ad42c08566bccdf63c021416f11254438d9a50c32c261bc99c66f8918cbd680.json"
  - ".sqlx/query-91f52c6ceee2ace6aa6d48096aa6235bf16621898d5bff5d513642e9b8578d40.json"
  - ".sqlx/query-a9634d7999af83d82e5630b8fbd747e6e2e195805881d82735e29dc35749bf43.json"
  - ".sqlx/query-b04c78c9e14aff3c3c9e6864c82c21552b05866d4cbc599dab06d6d938969e8f.json"
  - ".sqlx/query-c967e623a4d489bd79e6ae171f5bf17a4d24258113df48bed5f53f8f1e88ae5b.json"
  - ".sqlx/query-cbde6fa8d1527a1b4c7b49dca84807176ea55bd9c623dd5c4a8638447ac20570.json"
  - ".sqlx/query-cc3923bf31bfa007d2d4b3f714f410ff0e846e21ee290ba1c090ffce271507ac.json"
  - "crates/ai_tools/AGENTS.md"
  - "crates/ai_tools/src/import_workspace.rs"
  - "crates/ai_tools/src/import_workspace/lifecycle.rs"
  - "crates/ai_tools/src/import_workspace/lifecycle/test.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/databases/AGENTS.md"
  - "crates/databases/src/domain/ports.rs"
  - "crates/databases/src/domain/service/metadata.rs"
  - "crates/databases/src/domain/service/test/metadata.rs"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/lifecycle.rs"
  - "crates/documents/src/outbound/pg_document_repo.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/domain/ports.rs"
  - "crates/import/src/domain/service.rs"
  - "crates/import/src/domain/service/lifecycle.rs"
  - "crates/import/src/domain/service/notion_workspace.rs"
  - "crates/import/src/domain/service/notion_workspace/object.rs"
  - "crates/import/src/domain/service/notion_workspace/write.rs"
  - "crates/import/src/domain/service/notion_workspace/write/database.rs"
  - "crates/import/src/domain/service/notion_workspace/write/database/test.rs"
  - "crates/import/src/domain/service/tracker_workspace.rs"
  - "crates/import/src/domain/service/workspace/run/test.rs"
  - "crates/import/src/domain/service/workspace/run/test/reimport.rs"
  - "crates/import/src/domain/service/workspace/run/test/root.rs"
  - "crates/import/src/domain/service/workspace/run/test/tracker.rs"
  - "crates/import/src/domain/service/workspace/run/test/tracker/lifecycle.rs"
  - "crates/import/src/domain/service/workspace/run/test/writer.rs"
  - "crates/import/src/domain/service/workspace/scan/test.rs"
  - "crates/import/src/outbound/pg_import_repo.rs"
  - "crates/import/src/outbound/pg_import_repo/lifecycle.rs"
  - "crates/import/src/outbound/pg_import_repo/plan.rs"
  - "crates/import/src/outbound/pg_import_repo/plan/test.rs"
  - "crates/import/src/outbound/pg_import_repo/plan/test/reimport_after_delete.rs"
  - "crates/import/src/outbound/pg_import_repo/plan/test/reimport_after_delete/facts.rs"
  - "crates/initiative/AGENTS.md"
  - "crates/initiative/src/domain/ports.rs"
  - "crates/initiative/src/domain/service.rs"
  - "crates/initiative/src/domain/service/lifecycle.rs"
  - "crates/projects/AGENTS.md"
  - "crates/projects/src/domain/ports.rs"
  - "crates/projects/src/domain/service.rs"
  - "crates/projects/src/domain/service/lifecycle.rs"
  - "crates/projects/src/outbound/pg_project_repo.rs"
  - "docs/agent-guide/setup-cards.md"
  - "docs/development/database.md"
severity: user-facing
source: backfilled
---

# fix(import): recreate deleted workspace copies

[#11172](https://github.com/macro-inc/macro/pull/11172), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Finished import records can outlive their Macro copies. Re-importing a deleted workspace object then skips the owner's copy or links a teammate to the deleted entity.

## Fix

- Apply the same import-domain lifecycle policy to reviewed Notion, Linear and Jira plans, claims and finished relationship targets. Read document, folder, database and initiative facts through narrow owning-domain ports, independently of viewer permissions.
- Mint fresh ledger generations and write IDs for deleted copies, remove old written markers and obsolete reviewed-link metadata, and release stale team claims while preserving children and active leases. Recheck physical deletion after locking the finished generation so a restore completed while waiting preserves it.
- Honor personal verdicts when a reviewed team copy disappears: lookups may link an existing live copy, but only shared verdicts claim a replacement for the team.
- Report a deleted finished object individually and continue unrelated writes. Require a new plan when a linked data source no longer carries its database/tasks mapping.
- Check inventory facts with at most eight concurrent requests and renew generations sequentially. Split team lookup predicates by supported source so generic plans use PostgreSQL 14-compatible partial indexes. Keep one typed ledger-target mapping.
- Refresh shared destinations immediately before later page, task and database-body writes. Cover deletion, permission independence, late-write isolation, restore races, bounded concurrency and root recreation.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

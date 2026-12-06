---
pr: 12740
title: "fix(import): ask CRM to create each imported record once"
date: 2026-12-02
area: "import"
crates:
  - "ai_tools"
  - "crm"
  - "databases"
  - "import"
  - "macro_db_client"
  - "slack_integration"
  - "teams"
paths:
  - ".agents/rules/rust/code.md"
  - ".sqlx/query-0efcc896326a1500250bb129a4ed5a53c8e9632272c914dbfe06429704ca9d93.json"
  - ".sqlx/query-5d527964a4f47e638120a447e45244c61f3f73f28eb244536be056540a27a55f.json"
  - ".sqlx/query-7b16a63c27cb599f90962acf48df4ebfd79097c2a5d2122cbd1a71ffa8697960.json"
  - ".sqlx/query-7de9b560bc543968777cce5419ac5e84aa00bbb9f3cae19e436f9eb4cb3ff73c.json"
  - ".sqlx/query-91e4920af472ebc01589b1b6e37ffb0c4da2e7f9e987a0d963d7b50adb12fa54.json"
  - ".sqlx/query-9687f7c77f43f74927d69de7c6d7f1c88ae750d726015d37ef4e80f10e9d9124.json"
  - ".sqlx/query-a7fcd224d76efa30e6255d84cbe1a228df632d2dccb4f04220364168e38b7f1d.json"
  - ".sqlx/query-b277233a0588ad0b55f6094121bf0a08964439502535e68a3008e03d4e8aa0e0.json"
  - "Cargo.lock"
  - "crates/ai_tools/AGENTS.md"
  - "crates/ai_tools/src/crm_import.rs"
  - "crates/crm/AGENTS.md"
  - "crates/crm/Cargo.toml"
  - "crates/crm/src/domain.rs"
  - "crates/crm/src/domain/auth.rs"
  - "crates/crm/src/domain/companies_repo.rs"
  - "crates/crm/src/domain/crm_transfer/models.rs"
  - "crates/crm/src/domain/import_requests.rs"
  - "crates/crm/src/domain/model.rs"
  - "crates/crm/src/domain/pipeline_workflows.rs"
  - "crates/crm/src/domain/pipeline_workflows/models.rs"
  - "crates/crm/src/domain/pipeline_workflows/ops.rs"
  - "crates/crm/src/domain/pipelines.rs"
  - "crates/crm/src/domain/pipelines/requirements.rs"
  - "crates/crm/src/domain/record_import.rs"
  - "crates/crm/src/domain/record_import/test.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/domain/service/create_as.rs"
  - "crates/crm/src/domain/service/test.rs"
  - "crates/crm/src/inbound/axum_router.rs"
  - "crates/crm/src/outbound.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/contact_update.rs"
  - "crates/crm/src/outbound/companies_repo/import_requests.rs"
  - "crates/crm/src/outbound/companies_repo/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/create_company.rs"
  - "crates/crm/src/outbound/companies_repo/test/create_contact.rs"
  - "crates/crm/src/outbound/companies_repo/test/import_team_deletion.rs"
  - "crates/crm/src/outbound/import_requests.rs"
  - "crates/crm/src/outbound/member_access.rs"
  - "crates/crm/src/outbound/pipelines.rs"
  - "crates/crm/src/outbound/pipelines/test.rs"
  - "crates/crm/src/outbound/unfurl_resolver.rs"
  - "crates/crm/tests/pipeline_workflows.rs"
  - "crates/crm/tests/pipeline_workflows/imports.rs"
  - "crates/crm/tests/pipeline_workflows/member_access.rs"
  - "crates/crm/tests/pipeline_workflows/record_imports.rs"
  - "crates/databases/src/domain/models.rs"
  - "crates/databases/src/domain/service/storage.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/domain/ports.rs"
  - "crates/import/src/domain/ports/test.rs"
  - "crates/import/src/domain/service/attio_workspace/test.rs"
  - "crates/import/src/domain/service/crm_workspace.rs"
  - "crates/import/src/domain/service/hubspot_workspace/test.rs"
  - "crates/import/src/domain/service/notion_workspace.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/deals.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/resume.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/teammates.rs"
  - "crates/macro_db_client/migrations/20261202160236_crm_import_requests.sql"
  - "crates/slack_integration/src/outbound/import_ledger.rs"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/domain/model/error.rs"
  - "crates/teams/src/inbound/axum_router.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
  - "crates/teams/src/outbound/team_repo.rs"
  - "crates/teams/src/outbound/team_repo/test/delete_team.rs"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(import): ask CRM to create each imported record once

[#12740](https://github.com/macro-inc/macro/pull/12740), merged 2026-12-02.

## Symptom

Retrying an interrupted CRM import could duplicate or resurrect records or reset a pipeline's stages.

## Root cause

CRM committed record creation before the import journal marked it complete. Natural-key matching could also change after edits or merges.

## Fix

CRM persists a receipt keyed by team and request, reserves the result ID, and stamps completion in the record transaction. A replay returns the original result without rewriting the record.

## How it was found

_not recorded_

## Prevention

`crates/crm/tests/pipeline_workflows/imports.rs` and `record_imports.rs` cover replay and import lifecycle behavior. The company, contact, pipeline, and importer resume tests cover the associated write paths.

## Prior art

None found.

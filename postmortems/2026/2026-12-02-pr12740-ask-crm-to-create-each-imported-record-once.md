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
source: backfilled
---

# fix(import): ask CRM to create each imported record once

[#12740](https://github.com/macro-inc/macro/pull/12740), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A CRM import creates a record in CRM before it journals it (`CrmRecord` marker, then `mark_imported`). A write that stopped in that window, or a teammate taking over its stale claim, could make the record again. That happened for any record without a natural key (a pipeline, a company without a domain, a contact without an address). Natural keys were not enough either: after a merge, a rename or a moved address, a retry matched another record, made a second one, or brought a deleted one back. A replayed pipeline also rewrote its stages, which deleted the user's options and the values using them. This gates turning on further CRM importers.

## Fix

- **Receipts in CRM.** A new `crm_import_requests` table, primary key `(team_id, request_id)`. Receipts never expire, and a team's receipts go with the team. Each import create runs in this order:
  1. The caller's freshly loaded team must be the request's team, otherwise it fails with `CrmError::ImportTeamChanged` and nothing is read or written. The caller must also have CRM access.
  2. If the request already made its record, that record is returned as a replay. This happens before this call's input is validated.
  3. Otherwise CRM reserves the request with a fresh UUIDv7 record id, and the record's own transaction stamps it made. The stamp is a compare-and-set: a writer whose reservation was made by someone else first rolls back and resolves the request as a replay, so a deleted or merged record is never made again.

  A company or contact write rereads the receipt under its id lock, before any check it could refuse on. Any refused create rereads it again. So a stale writer resolves the replay, never a refusal or another record that now holds the domain. The member's membership in the request's team and their CRM access are checked again inside the record's own transaction (a company, contact or pipeline), after every lock wait and just before the stamp. That check takes a share lock on the member's `team_user` row, held through the commit with a 5 s `lock_timeout` that returns `Contended`, so a removal or a CRM-access change waits for the write. A contact's completion is a separate, checked transition. See `crates/crm/src/domain/import_requests.rs` and `crates/crm/src/outbound/import_requests.rs`.
- **Per kind, a replay of a made request returns:**
  - **Company or contact** (`CrmService::import_company` / `import_contact`): the record, or its merge survivor, wherever it is filed now. Once it is deleted, or the viewer can no longer see it (hidden, or under a hidden company), it is `Unavailable` and never made again. A contact is completed only after its further addresses. An unfinished contact is finished by its receipt's id with the current call's addresses, without resolving its company again; a replan with no addresses also works.
  - **Pipeline** (`PipelineWorkflowService::import_pipeline`): made with its stages and import fields in the one provisioning transaction, which also marks the receipt. A replay returns it untouched, whatever was edited since and whatever the source's stages are now. Once trashed: `Unavailable`. A concurrent create for the same request loses on the pipeline id or on the stamp, then reads the winner.
  - **Deal entry** (`import_entry`): the pipeline and the record it tracks are authorized before anything is reserved; a merged-away id is resolved to its survivor first. Under the pipeline guard, the receipt is locked before the create-only defaults and stage rules. A refusal before the guard rereads the receipt, so a stale writer replays. The row, with the receipt's reserved id, and its stamp commit in one transacti

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/12740)._

## How it was found

_not recorded_

## Prevention

Red first. Against the previous head, 9 of the new tests failed at their assertions:
- the deal row and receipt commit together
- an entry of a trashed pipeline is unavailable
- a refused member leaves no receipt
- a hidden company is unavailable
- an unfinished contact is finished after a zero-address replan
- an unfinished contact moved away from its deleted company is finished
- a pipeline replay is not refused for new stages
- a stale company writer does not remake a deleted company
- a stale contact writer does not remake a deleted contact

The typed team-change tests could not compile against the previous head.
- **crm, real Postgres** (`crates/crm/tests/pipeline_workflows/{imports,record_imports}.rs`):
  - A pipeline replay keeps a relabelled stage, a renamed field and an entry at that stage. A teammate's replay gets the same pipeline.
  - A trashed pipeline is unavailable.
  - Two concurrent imports make one pipeline.
  - A request planned for another team is refused.
  - One entry per request, including two concurrent writers. A deleted entry is unavailable.
  - A company merged away replays as its survivor, for the writer and for a teammate. A deleted company is unavailable.
  - A contact stopped before its further addresses is finished.
  - A contact moved to another company replays as itself.
  - A deal entry whose stamp fails leaves no row. A teammate then the writer add it once.
  - An entry replays as itself after its link is edited.
  - An entry of a trashed pipeline is unavailable.
  - An unfinished contact is finished after it moved away from its deleted company, after a zero-address replan, and after a stop following one further address.
  - A hidden company is unavailable to a member.
  - A pipeline replay is not refused for stages a new pipeline would refuse.
  - The same token for an interactive create and an import makes different records; the reserved id is UUIDv7.
  - Every import path refuses a team change with the typed error and writes no receipt.
  - A member without CRM access leaves no receipt.
  - Stale company, contact and pipeline writers do not remake a deleted record. These are repository tests.
  - Barrier tests: writer B is held after reading its unmade reservation (a reservation notification plus a held domain lock or company row) while writer A makes the record and the user changes it.
    - A stale company writer whose domain went to another company replays as Unavailable instead of adopting that company.
    - A stale contact writer whose contact was moved away from its deleted company replays that contact.
  - A membership move during a filed contact's write is a typed team change, with no contact and no made receipt. A same-team CRM denial stays `AccessDenied`.
  - A deal for a company the member cannot see reserves nothing.
  - A deal for a merged company tracks its visible survivor. A hidden survivor reserves nothing.
  - A stale deal writer that meets a newly added stage rule (under the guard) or a h

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/12740)._

## Prior art

_not recorded_

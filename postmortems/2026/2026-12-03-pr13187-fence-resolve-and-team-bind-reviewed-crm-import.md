---
pr: 13187
title: "fix(import): fence, resolve and team-bind reviewed CRM import writes"
date: 2026-12-03
area: "import"
crates:
  - "ai_tools"
  - "complete_graph"
  - "crm"
  - "entity_access"
  - "import"
  - "slack_integration"
  - "web"
paths:
  - ".sqlx/query-0b814edbe2e574ebb5bea5efc58d08c04402fb3ea64d6993b427f862ed834cfd.json"
  - ".sqlx/query-11678358fe9b2d93add7243ef24294d398d61464d4e595eb801aabae63a6b21e.json"
  - ".sqlx/query-1ba455fcad44d203141e67b158c12b992033154e8b907982a8803800fbe3420c.json"
  - ".sqlx/query-28909d693a42baee7e3665cf10d7c9247d0a280fd1b731ccc917bcb628e38f43.json"
  - ".sqlx/query-2984bb8ed259077d64c232a760e416c18ba96579aa75fc23a3ddce53fcedbcd3.json"
  - ".sqlx/query-38b0d918752da651e3291321a47dff4b6a4440dcd8784a577933b94c77f13ffa.json"
  - ".sqlx/query-473a2e9859766e8d0d8055ce55ba6539a60c2fef08f78179da47ae539c44b922.json"
  - ".sqlx/query-5ba578a5d8eb4a1c0e5015d32214c9a39ddde133dbef2abb4277091c875fdcb8.json"
  - ".sqlx/query-62753fb0a2baac853113468f0376bada55647f7dc91800e6caa3844319918102.json"
  - ".sqlx/query-71c8c3226bd28719bc8cd5af8c06a29576a9d6f28c6053f2a12e438fbc966719.json"
  - ".sqlx/query-74e19a7550bd7772d36a3762288ae7d2b75e288506e7652fb2489b684db14c37.json"
  - ".sqlx/query-81a30b916f4f06517af0c823fe058625d5b885bc3191a660d6e419f335b9d033.json"
  - ".sqlx/query-85ae0455255fb3384d9625e4437672bf903509eefd1a5d36dd74be0995b2bbda.json"
  - ".sqlx/query-caeb2de0c0f0cd965a58a53879f48c2c2a447d5cf72f22217dab5aa6754a83d7.json"
  - ".sqlx/query-cbaa8def780cfddea40c88ac7e4ae7c8b8d546e9fabc7b635afb87a27e026967.json"
  - ".sqlx/query-d037ab907a0b951b7205be46ec0a856bf9e29b0ad362ff48a428e3d76da940fb.json"
  - ".sqlx/query-db3d698cefc2c764114dd7a97418e4f10d61865a719ac29b63738596e9c7ea85.json"
  - ".sqlx/query-dd6f135df84e548c41f0544d4a625c320a9dd96308d3f3d861a63699d000914c.json"
  - ".sqlx/query-e93812ff1e8a71c20956063d783adaccafff69fab0c5edeacfcd1924e7bb8fa1.json"
  - "apps/web/src/features/agent-reviews/core/import-plan.test.ts"
  - "apps/web/src/features/agent-reviews/core/import-plan.ts"
  - "crates/ai_tools/AGENTS.md"
  - "crates/ai_tools/src/crm_import.rs"
  - "crates/complete_graph/src/schema/test/crm_record.rs"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/auth.rs"
  - "crates/crm/src/domain/auth/test.rs"
  - "crates/crm/src/domain/pipeline_workflows.rs"
  - "crates/crm/src/domain/pipelines.rs"
  - "crates/crm/src/domain/record_import.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/domain/service/create_as.rs"
  - "crates/crm/src/outbound/pipelines.rs"
  - "crates/crm/tests/pipeline_workflows.rs"
  - "crates/crm/tests/pipeline_workflows/import_membership.rs"
  - "crates/crm/tests/pipeline_workflows/record_import_team.rs"
  - "crates/crm/tests/pipeline_workflows/record_imports.rs"
  - "crates/crm/tests/pipeline_workflows/record_resolves.rs"
  - "crates/entity_access/AGENTS.md"
  - "crates/entity_access/src/domain/models.rs"
  - "crates/entity_access/src/domain/ports.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/domain/service/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/import_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/test/import_access.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/src/domain/models.rs"
  - "crates/import/src/domain/models/notion_run.rs"
  - "crates/import/src/domain/ports.rs"
  - "crates/import/src/domain/service.rs"
  - "crates/import/src/domain/service/attio_workspace/test.rs"
  - "crates/import/src/domain/service/crm_workspace.rs"
  - "crates/import/src/domain/service/crm_workspace/plan.rs"
  - "crates/import/src/domain/service/hubspot_workspace/test.rs"
  - "crates/import/src/domain/service/notion_workspace.rs"
  - "crates/import/src/domain/service/notion_workspace/object.rs"
  - "crates/import/src/domain/service/notion_workspace/report.rs"
  - "crates/import/src/domain/service/notion_workspace/start.rs"
  - "crates/import/src/domain/service/tracker_workspace.rs"
  - "crates/import/src/domain/service/tracker_workspace/claim.rs"
  - "crates/import/src/domain/service/tracker_workspace/claim/test.rs"
  - "crates/import/src/domain/service/workspace/events.rs"
  - "crates/import/src/domain/service/workspace/run.rs"
  - "crates/import/src/domain/service/workspace/run/test.rs"
  - "crates/import/src/domain/service/workspace/run/test/attio.rs"
  - "crates/import/src/domain/service/workspace/run/test/events.rs"
  - "crates/import/src/domain/service/workspace/run/test/folders.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/busy.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/cancel.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/handoff.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/parked.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/recorded.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/team.rs"
  - "crates/import/src/domain/service/workspace/run/test/hubspot/teammates.rs"
  - "crates/import/src/domain/service/workspace/run/test/inline/review.rs"
  - "crates/import/src/domain/service/workspace/run/test/rollout.rs"
  - "crates/import/src/domain/service/workspace/run/test/tracker.rs"
  - "crates/import/src/domain/service/workspace/run/test/tracker/clickup.rs"
  - "crates/import/src/domain/service/workspace/run/test/tracker/lifecycle.rs"
  - "crates/import/src/domain/service/workspace/run/test/writer.rs"
  - "crates/import/src/domain/service/workspace/scan/test.rs"
  - "crates/import/src/inbound/axum_router.rs"
  - "crates/import/src/inbound/axum_router/test.rs"
  - "crates/import/src/inbound/toolset/import_from_attio.rs"
  - "crates/import/src/inbound/toolset/import_from_hubspot.rs"
  - "crates/import/src/inbound/toolset/import_from_notion.rs"
  - "crates/import/src/inbound/toolset/import_from_tracker.rs"
  - "crates/import/src/outbound/pg_import_repo.rs"
  - "crates/import/src/outbound/pg_import_repo/lifecycle.rs"
  - "crates/import/src/outbound/pg_import_repo/notion_run.rs"
  - "crates/import/src/outbound/pg_import_repo/notion_run/test.rs"
  - "crates/import/src/outbound/pg_import_repo/plan.rs"
  - "crates/import/src/outbound/pg_import_repo/plan/held.rs"
  - "crates/import/src/outbound/pg_import_repo/plan/test.rs"
  - "crates/import/src/outbound/pg_import_repo/plan/test/held_claims.rs"
  - "crates/slack_integration/src/outbound/import_ledger.rs"
severity: user-facing
source: backfilled
---

# fix(import): fence, resolve and team-bind reviewed CRM import writes

[#13187](https://github.com/macro-inc/macro/pull/13187), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A reviewed CRM import plan could still go wrong after #12740 in four ways:

- A worker whose team claim was taken over, or whose run was taken over (including by its own process after a lease expiry), could still journal and mark the row.
- Journaled and teammate-linked CRM ids were trusted without asking CRM, so a trashed pipeline, a deleted row or a merged company was linked or marked as live.
- A plan reviewed for one team could be written into another team if the viewer's membership moved between review and write, and a natural-key lookup could match a record in the new team.
- The pipeline import permission check read team membership and CRM access in two statements.

The CRM import flag stays off.

## Fix

Commits are grouped so they can be reviewed range by range:

| Range | Commit | What |
| --- | --- | --- |
| A1 | `fix(import): fence a CRM write out of a row whose claim it lost` | `record_held` and `finish_importing` journal and finalise a team row only while the row still holds this team's claim and the run's lease is live, in one statement. A fenced-out write leaves the row importing and files nothing. |
| A2 | `fix(import): read journaled and linked CRM records through CRM` | New `CrmImportWriter::resolve`. The marker fast path and teammate links resolve through CRM: a merged record files the survivor, an unavailable one is reported `CrmRecordUnavailable` and is never written fresh. |
| B | `fix(import): write a reviewed CRM plan only into the team it was staged for` | The plan stores its CRM team at staging. A row whose viewer's team changed fails with "your team changed since this import was planned; plan it again" before any claim. `company_by_domain` and `contact_by_email` take that team and refuse with `ImportTeamChanged`. |
| SF1 | `feat(entity_access): read import membership with CRM access in one statement`, `fix(crm): classify import membership where the grant is decided` | `import_pipeline_access`, `import_company_access` and `import_contact_access` read the grant and the team membership in one snapshot. CRM classifies import membership where the grant is decided. |
| Epoch | `fix(import): fence a run re-adopted by its own process` | The lease token is `(lease_owner, adoptions)`. `take_run` and adoption return it; `renew_lease`, `release_lease` and both A1 fences match it, and the fences also require `status = 'importing'`. A process that re-adopts its own run after a lease expiry now fences out the earlier job: its renewal fails (lease lost) and its journal and finish are refused. No migration: `adoptions` already counts each adoption. |
| Contended | `fix(crm): report a locked pipeline on an import resume as contended` | On an import resume, a pipeline row still locked after the 5 s `lock_timeout` (55P03, or 40P01) returns `CrmError::Contended` (retry later), as the other import paths do since #12740, instead of a storage error. Interactive reads are unchanged. |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-reviews/core/import-plan.test.ts`
- `crates/crm/tests/pipeline_workflows.rs`
- `crates/crm/tests/pipeline_workflows/import_membership.rs`
- `crates/crm/tests/pipeline_workflows/record_import_team.rs`
- `crates/crm/tests/pipeline_workflows/record_imports.rs`
- `crates/crm/tests/pipeline_workflows/record_resolves.rs`

## Prior art

_not recorded_

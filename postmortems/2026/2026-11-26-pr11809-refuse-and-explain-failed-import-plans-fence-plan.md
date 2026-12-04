---
pr: 11809
title: "fix(import): refuse and explain failed import plans; fence plan writes to the review's ready plan"
date: 2026-11-26
area: "import"
crates:
  - "agent_code_mode"
  - "agent_harness"
  - "agent_runtime_protocol"
  - "agent_session"
  - "import"
  - "import_notion"
  - "macro_db_client"
  - "web"
paths:
  - ".sqlx/query-0d47b453a7ebada1217febc733aeaf394bf3499a374e94188140fc505b881c30.json"
  - ".sqlx/query-484e67d6fecf641f7660b769f5085c99290dddc77cd1b99d7cf4472e0df2f9af.json"
  - ".sqlx/query-49f6276df1a58afd33a5e760b8fc5993a35d05a1c59fa3fa4d7c0801d94604c8.json"
  - ".sqlx/query-5121bb0e04c7dd511b9f9a09c4746231fd5f53cba7f5eaba1ad3ae09f1a9b743.json"
  - ".sqlx/query-5b99b19436da331b47dec43eca2e290f0aa63076dbfed6d90e304c024580004a.json"
  - ".sqlx/query-6a3110096cf9881f19a64ed2a89e461c8c91369fd95a969141255102eb16aca7.json"
  - ".sqlx/query-77dba6bba5b2e69d6a86df6d9e05e84b8cce232b0c1bcb49e1e2b52d157f4ddd.json"
  - ".sqlx/query-7f716a736e0c02540f977c1243086ec334cf056a203261f6af70dfd1ab7da744.json"
  - ".sqlx/query-81a13922aa813cbedfacc783917984fbffd56e6655fe75b47a1c0ec8da2aabcf.json"
  - ".sqlx/query-87a519b804d85bcf27e0551c2cee51b4979d0351130a70a21d9facacc79917d0.json"
  - ".sqlx/query-99a97f3fc8c49d8e045c22aa724896e30afe473662ff91dd2f6e5af1a3c2e26b.json"
  - ".sqlx/query-a90bb41d7ba4f32adec3b8b4393918a941d36399c4f10e90ec20f6fd7383b97b.json"
  - ".sqlx/query-bc77dd8c7b4e9660db516e99f7d32a941204aff27ecfcf8830d36964a089900f.json"
  - ".sqlx/query-cf56b8dea26362b2f790c18cfa06afee4bef5cc603adca4a6ddec895f477b8ee.json"
  - ".sqlx/query-e9cf45c5b7a81fc63b3c21f5b27ed94813c26275b5a2a0dd3690f84584dbf8f1.json"
  - ".sqlx/query-ed041c2746913e1250e2b14c9c1037e60b292e39c679b6461cbb9330a62d69cd.json"
  - "Cargo.lock"
  - "apps/web/src/features/agent-reviews/components/import-plan-card.tsx"
  - "apps/web/src/features/agent-reviews/components/import-plan-row.tsx"
  - "apps/web/src/features/agent-reviews/core/import-plan.test.ts"
  - "apps/web/src/features/agent-reviews/core/import-plan.ts"
  - "apps/web/src/features/agent-reviews/primitives/import-review.test.ts"
  - "apps/web/src/features/agent-reviews/primitives/import-review.ts"
  - "apps/web/src/features/agent-reviews/queries/import-plan.ts"
  - "apps/web/src/features/agent-reviews/views/import-review.test.tsx"
  - "apps/web/src/features/agent-reviews/views/import-review.tsx"
  - "apps/web/src/features/block-agent/components/session-event-row.test.tsx"
  - "apps/web/src/features/block-agent/components/session-event-row.tsx"
  - "apps/web/src/features/import-jobs/browser-test/tray.browser.e2e.ts"
  - "apps/web/src/features/import-jobs/browser-test/tray.tsx"
  - "apps/web/src/features/import-jobs/components/import-jobs-tray.test.tsx"
  - "apps/web/src/features/import-jobs/components/import-jobs-tray.tsx"
  - "apps/web/src/features/import-jobs/context/contracts.ts"
  - "apps/web/src/features/import-jobs/core/import-job.test.ts"
  - "apps/web/src/features/import-jobs/core/import-job.ts"
  - "apps/web/src/features/import-jobs/dismissed-runs.ts"
  - "apps/web/src/features/import-jobs/import-jobs.tsx"
  - "apps/web/src/features/import-jobs/primitives/import-jobs.test.ts"
  - "apps/web/src/features/import-jobs/primitives/import-jobs.ts"
  - "apps/web/src/features/import-jobs/views/import-jobs-tray.tsx"
  - "apps/web/src/lib/i18n/locales/en/import-jobs.ts"
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "apps/web/src/lib/service-clients/service-agent-reviews/generated/types.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/importRun.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/importRunErrorKind.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/notionImportReport.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/notionImportReportError.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/notionImportReportErrorKind.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/runErrorKind.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-cognition/import.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/domain/models.rs"
  - "crates/agent_code_mode/src/domain/reviews.rs"
  - "crates/agent_code_mode/src/domain/reviews/test.rs"
  - "crates/agent_code_mode/src/inbound/axum_router.rs"
  - "crates/agent_harness/src/domain/service/test/notifications.rs"
  - "crates/agent_runtime_protocol/Cargo.toml"
  - "crates/agent_runtime_protocol/src/domain/notification.rs"
  - "crates/agent_runtime_protocol/src/domain/notification/test.rs"
  - "crates/agent_session/src/outbound/notifications/test.rs"
  - "crates/import/AGENTS.md"
  - "crates/import/Cargo.toml"
  - "crates/import/src/domain/models.rs"
  - "crates/import/src/domain/ports.rs"
  - "crates/import/src/domain/service.rs"
  - "crates/import/src/domain/service/notion_workspace.rs"
  - "crates/import/src/domain/service/notion_workspace/object.rs"
  - "crates/import/src/domain/service/notion_workspace/report.rs"
  - "crates/import/src/domain/service/notion_workspace/report/test.rs"
  - "crates/import/src/domain/service/notion_workspace/reserve/failure.rs"
  - "crates/import/src/domain/service/notion_workspace/start.rs"
  - "crates/import/src/domain/service/test/admission.rs"
  - "crates/import/src/domain/service/tracker_workspace.rs"
  - "crates/import/src/domain/service/workspace.rs"
  - "crates/import/src/domain/service/workspace/events.rs"
  - "crates/import/src/domain/service/workspace/run.rs"
  - "crates/import/src/domain/service/workspace/run/test.rs"
  - "crates/import/src/domain/service/workspace/run/test/events.rs"
  - "crates/import/src/domain/service/workspace/scan/test.rs"
  - "crates/import/src/inbound/axum_router/test.rs"
  - "crates/import/src/inbound/toolset.rs"
  - "crates/import/src/inbound/toolset/import_from_notion.rs"
  - "crates/import/src/inbound/toolset/import_from_notion/test.rs"
  - "crates/import/src/inbound/toolset/import_from_tracker.rs"
  - "crates/import/src/inbound/toolset/import_from_tracker/test.rs"
  - "crates/import/src/outbound/pg_import_repo.rs"
  - "crates/import/src/outbound/pg_import_repo/notion_run.rs"
  - "crates/import/src/outbound/pg_import_repo/notion_run/test.rs"
  - "crates/import/src/outbound/pg_import_repo/plan.rs"
  - "crates/import/src/outbound/pg_import_repo/test.rs"
  - "crates/import_notion/AGENTS.md"
  - "crates/import_notion/src/domain/ports.rs"
  - "crates/import_notion/src/outbound/rest.rs"
  - "crates/import_notion/src/outbound/rest/test.rs"
  - "crates/import_notion/src/outbound/rest/wire.rs"
  - "crates/macro_db_client/AGENTS.md"
paths_total: 113
severity: user-facing
source: enriched
---

# fix(import): refuse and explain failed import plans; fence plan writes to the review's ready plan

[#11809](https://github.com/macro-inc/macro/pull/11809), merged 2026-11-26.

## Symptom

A failed import plan could appear ready, be approved after failure or replacement, or trigger repeated planning with no useful failure explanation.

## Root cause

The present and approve paths did not enforce run state and review ownership, and the UI and agent messages lacked typed failure reasons.

## Fix

Check reviewability before presentation and require `start_reviewed_write` to atomically admit only a ready run held by the approving review. Classify connection failures and use `RunErrorKind` for review cards, tray entries, and agent messages.

## How it was found

_not recorded_

## Prevention

Add workspace run and repository tests for the reviewed-write fence, provider error tests, and web import review and tray exception coverage.

## Prior art

None found.

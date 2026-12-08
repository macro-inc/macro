---
pr: 8852
title: "fix(crm): restore saved board order and clarify cards"
date: 2026-11-04
area: "crm"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "complete_graph"
  - "crm"
  - "databases"
  - "document_storage_service"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".agents/skills/git/SKILL.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/Checkbox.tsx"
  - "apps/web/src/features/block-database/component/DatabaseGrid.tsx"
  - "apps/web/src/features/block-database/queries/board-positions.test.tsx"
  - "apps/web/src/features/block-database/queries/board-positions.ts"
  - "apps/web/src/features/block-database/queries/views.test.ts"
  - "apps/web/src/features/block-database/queries/views.ts"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/board.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/board.html"
  - "apps/web/src/features/crm/browser-test/board.tsx"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/queries/keys.ts"
  - "apps/web/src/features/crm/queries/pipeline-positions.test.tsx"
  - "apps/web/src/features/crm/queries/pipeline-views.test.ts"
  - "apps/web/src/features/crm/queries/pipeline-views.ts"
  - "apps/web/src/features/database/README.md"
  - "apps/web/src/features/database/components/database-board.test.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/components/database-mention-label.tsx"
  - "apps/web/src/features/database/components/grid-cell.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/core/grid-cell-editor.ts"
  - "apps/web/src/features/database/views/database-board-switch.test.tsx"
  - "apps/web/src/features/database/views/database-board-view.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/agent_code_mode/src/domain/operations.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "crates/complete_graph/src/schema/test/crm_record.rs"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/pipelines.rs"
  - "crates/crm/src/inbound/pipelines.rs"
  - "crates/crm/tests/pipelines.rs"
  - "crates/databases/AGENTS.md"
  - "crates/databases/src/domain/service/storage.rs"
  - "crates/databases/src/domain/storage.rs"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/databases.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/GetCrmPipelineViewPositionsData.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/GetCrmPipelineViewPositionsResponse.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/GetCrmPipelineViewPositionsResponses.md"
  - "packages/sdk-docs/reference/src/entities/crm/pipeline/README.md"
  - "packages/sdk-docs/reference/src/entities/crm/pipeline/classes/CrmPipeline.md"
  - "packages/sdk-docs/reference/src/entities/crm/pipeline/classes/PipelineTable.md"
  - "packages/sdk-docs/reference/src/entities/crm/pipeline/classes/PipelineView.md"
  - "packages/sdk-docs/reference/src/macro/README.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/README.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm/pipeline.ts"
  - "packages/sdk/src/macro.ts"
  - "packages/sdk/tests/backlog-entities.test.ts"
  - "services/document_storage_service/src/api/swagger.rs"
  - "tooling/pii/scan.py"
  - "tooling/pii/test_scan.py"
severity: user-facing
source: enriched
---

# fix(crm): restore saved board order and clarify cards

[#8852](https://github.com/macro-inc/macro/pull/8852), merged 2026-11-04.

## Symptom

Pipeline board card order reverted after reload. Cards also truncated company names and field values.

## Root cause

The pipeline board saved moves but did not load saved positions. Card layout constrained labels and values to truncated lines.

## Fix

Pipeline position queries read saved positions per view with permission and lifecycle checks. The SDK exposes the same read through `PipelineView.positions()`. Shared board cards wrap company names and values and align their drag control.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/queries/pipeline-positions.test.tsx`, `browser-test/board.browser.e2e.ts`, and `crates/crm/tests/pipelines.rs` cover saved order and access.

## Prior art

None found.

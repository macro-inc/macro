---
pr: 14744
title: "fix(crm): let agents sort saved pipeline views"
date: 2026-12-08
area: "crm"
crates:
  - "crm_core"
  - "crm_inbound"
  - "sdk"
  - "web"
  - "docs"
  - "code-mode-sdk"
  - "sdk-mcp"
  - "backend_integration_tests"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/editPipelineRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/editPipelineRequestViewSort.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/pipelineFieldsAllOf.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/pipelineSavedView.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/pipelineSortField.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/pipelineViewSortRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/pipelineViewSortRequestViewId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/databases/crm/core/AGENTS.md"
  - "crates/databases/crm/core/src/crm_transfer/test.rs"
  - "crates/databases/crm/core/src/pipeline_workflows.rs"
  - "crates/databases/crm/core/src/pipeline_workflows/models.rs"
  - "crates/databases/crm/core/src/pipeline_workflows/ops.rs"
  - "crates/databases/crm/inbound/AGENTS.md"
  - "crates/databases/crm/inbound/Cargo.toml"
  - "crates/databases/crm/inbound/src/pipeline_workflows.rs"
  - "crates/databases/crm/inbound/src/pipeline_workflows/models.rs"
  - "crates/databases/crm/inbound/src/pipeline_workflows/view_sort.rs"
  - "crates/databases/crm/inbound/src/toolset/pipelines.rs"
  - "crates/databases/crm/inbound/src/toolset/pipelines/edit_pipeline.rs"
  - "crates/databases/crm/inbound/src/toolset/pipelines/list_pipelines.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows/http.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows/member_access.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows/sort_race.rs"
  - "docs/agent-guide/crm.md"
  - "packages/code-mode-sdk/src/documentation.test.ts"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm/pipeline.ts"
  - "packages/sdk/tests/pipeline-entries.test.ts"
severity: user-facing
source: written
---

# fix(crm): let agents sort saved pipeline views

[#14744](https://github.com/macro-inc/macro/pull/14744).

## Symptom

Ask Macro could not persist a requested pipeline sort through the pipeline workflow, even when the target was a named saved view.

## Root cause

Pipeline workflow results discarded saved views already present in the table response. The edit model only accepted pipeline metadata, fields and options. The SDK exposed low-level operation batches but lacked a field-name sort operation, so neither discovery nor the normal workflow expressed the requested change.

The first sort implementation appended the copied saved query after schema edits. Deleting a filtered field cleaned its references, but the later sort update restored the old filter and failed validation.

## Fix

Expose saved views and current sorts, resolve sort fields by name, and update the saved query through the existing authorized operation path. Preserve filters and layout under the table's read version. Apply the sort operation before schema edits so normal deletion cleanup removes stale references. Refuse a sort on a field deleted in the same edit, since cleanup would silently discard the requested sort. Refuse browser-local All records explicitly. Expose the saved-view operation through SDK handles and invalidate both participating table caches after success.

## How it was found

A customer report prompted inspection of pipeline tools, workflow requests, SDK operations and view persistence. The new HTTP regression fails on the main-base implementation because viewSort is rejected.

## Prevention

HTTP coverage saves and clears a sort without changing the filter or board layout; invalid fields, duplicate keys, cross-pipeline views and All records are refused before mutation. Existing access tests cover a view-only member's sort refusal. SDK coverage includes distinct handles for the same pipeline, and generated tool/code-mode contracts keep the capability discoverable. A combined field-deletion and sort regression verifies cleaned filters and board fields, plus the persisted new sort; it fails with HTTP 400 before the ordering fix. A second case verifies that deleting the requested sort field is refused without changing columns or views; before the refusal it returned success with the sort erased. An HTTP race regression injects a concurrent saved-view filter update between `edit`'s overview read and `apply_ops`, verifying that `/edit` automatically attaches the read table version, refuses with HTTP 409 without overwriting the concurrent filter, and succeeds on retry with the concurrent filter preserved.

## Prior art

- #13961: personal All records preferences and shared named views use different persistence scopes.
- #8852: restore saved board order through the selected view and its authorization lifecycle.
- #10272: direct tools and SDK code mode expose different capabilities; verify both paths.

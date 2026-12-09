---
pr: 14950
title: "fix(crm): reject read-only fields in pipeline stage requirements"
date: 2026-12-08
area: "crm"
crates:
  - "crm_core"
  - "backend_integration_tests"
  - "sdk"
paths:
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/main.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/activity.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/src/entities/crm/pipeline.ts"
  - "postmortems/2026/2026-12-08-pr14950-reject-read-only-fields-in-pipeline-stage-requirements.md"
severity: user-facing
source: written
---

# fix(crm): reject read-only fields in pipeline stage requirements

[#14950](https://github.com/macro-inc/macro/pull/14950).

## Symptom

Calling `PUT /crm/pipelines/{id}/stage-requirements` (or `CrmPipeline.setStageRequirements`) with a company pipeline's read-only `Last Interaction` column in `requiredColumnIds` succeeded with `204 No Content` instead of `400 Bad Request`. Once saved, no deal could be added or moved into that stage across any surface (`Fill in Last Interaction before entering <Stage>`), even when the company already had a non-null `Last Interaction` timestamp.

## Root cause

`PipelineServiceImpl::set_stage_requirement` (`crates/databases/crm/core/src/pipelines.rs`) validated the rule against raw `self.databases.storage_tables(pipeline.database_id)` and used the pre-lock `Pipeline` snapshot rather than re-reading after `lock_write`. Because `databases_core` marks plain stored columns `writable: true` and company pipelines mark `Last Interaction` read-only only inside `pipeline_table` (`activity::decorate_columns`), `requirements::validate_rule` saw `writable: true` and persisted the rule. On stage entry, `check_stage_requirements` reads persisted `storage_row_cells` (where `Last Interaction` is never stored), while `activity::validate_writes` rejects writing `Last Interaction` as read-only.

## Fix

Updated `PipelineServiceImpl::set_stage_requirement` to re-read the pipeline row via `self.repo.get_many(&[pipeline.id])` after acquiring `lock_write` (matching `guard_write`'s lock-then-reread order so concurrent lazy `Last Interaction` upgrades are observed) and load the table via `self.pipeline_table(&pipeline)` so `activity::decorate_columns` marks `Last Interaction` non-writable before `requirements::validate_rule` runs. Updated `CrmPipeline.setStageRequirements` TSDoc and `docs/agent-guide/crm.md` to clarify that only editable fields can be required.

## How it was found

Identified during code review of `Last Interaction` company pipeline schema decoration and stage-requirement validation (MACRO-8764), then confirmed with service and HTTP integration tests.

## Prevention

Added `activity::read_only_last_interaction_cannot_be_required_even_across_concurrent_upgrade` in `crates/testing/backend_integration_tests/tests/crm/pipelines/activity.rs` (covering both steady-state rejection and a concurrent `last_activity_column_id` upgrade before `lock_write`) and `stage_requirements::put_stage_requirement_rejects_read_only_last_interaction_with_400` in `crates/testing/backend_integration_tests/tests/crm/http/main.rs`.

## Prior art

- [#14730](https://github.com/macro-inc/macro/pull/14730) `postmortems/2026/2026-12-08-pr14730-sort-company-pipelines-by-last-interaction.md`: introduced the read-only company pipeline `Last Interaction` column decorated via `activity::decorate_columns` inside `pipeline_table` without persisting cells in `storage_row_cells`.
- [#14755](https://github.com/macro-inc/macro/pull/14755) `postmortems/2026/2026-12-08-pr14755-report-busy-pipeline-view-saves-as-retryable.md`: routed ordinary pipeline writes including `set_stage_requirement` through `lock_write(...).into_guard()?` for retryable lock contention handling.
- [#8850](https://github.com/macro-inc/macro/pull/8850): added pipeline stage requirements (`requirements::validate_rule` and `check_stage_requirements`), relying on `!column.writable` on the table schema to reject non-editable fields before persistence.

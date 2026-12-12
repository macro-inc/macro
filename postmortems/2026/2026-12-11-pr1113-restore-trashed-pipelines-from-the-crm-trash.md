---
pr: 1113
title: "fix(crm): restore trashed pipelines from the CRM Trash"
date: 2026-12-11
area: "crm"
crates:
  - "crm_core"
  - "crm_inbound"
  - "backend_integration_tests"
  - "document_storage_service"
  - "web"
  - "docs"
  - "sdk"
  - "sdk-mcp"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/context/pipelines.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/mailbox-removal-settings.tsx"
  - "apps/web/src/features/crm/queries/has-pipelines.test.ts"
  - "apps/web/src/features/crm/queries/keys.ts"
  - "apps/web/src/features/crm/queries/pipelines.ts"
  - "apps/web/src/features/crm/views/crm-settings.test.tsx"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.test.tsx"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/databases/crm/inbound/src/pipelines.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows/sort_race.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk-mcp/src/__snapshots__/kinds.snapshot.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm/pipelines.ts"
  - "packages/sdk/src/utils/verbs.ts"
  - "postmortems/2026/2026-12-11-pr1113-restore-trashed-pipelines-from-the-crm-trash.md"
  - "services/document_storage_service/src/api/swagger.rs"
severity: user-facing
source: written
---

# fix(crm): restore trashed pipelines from the CRM Trash

[#1113](https://github.com/macro-inc/macro-internal/pull/1113).

## Symptom

Trashing a pipeline said the pipeline and its entries would move to the
Trash, but the CRM Trash in Settings listed only deleted and removed
companies and people. A trashed pipeline could be brought back only by
calling the trash endpoint with `trashed: false` by hand.

## Root cause

Pipeline trash (`crm_pipeline_entities.trashed_at`) shipped with a write
in both directions but no read: `PipelineService::list` drops trashed
pipelines and nothing else returned them, so no surface could offer
Restore. The CRM Trash was built for mailbox removals and record
deletions and never learned about pipelines.

## Fix

`GET /crm/pipelines/trash` lists the caller's own trashed pipelines in
their team's CRM, newest first and at most 100, the same rule the
restore endpoint's owner receipt applies. Settings → CRM's Trash lists
them after the removals with Restore. Restoring inserts the pipeline
into the sidebar's cached list at once and reads both lists again; the
trashed list is a context of the live pipeline list's query key, so
every existing refresh of the live list also refreshes it.

## How it was found

A dev walk of pipeline trashing found no way back in the app.

## Prevention

`trash_lists_the_owners_trashed_pipelines_newest_first` pins who sees
which trashed pipeline and the order. Web tests pin that a restore puts
the pipeline back in the open sidebar list before the server answers
again, that a pipeline that already left the Trash reads the Trash
again, and that the Trash shows a pipeline when it holds no removals.

## Prior art

- [#13238](https://github.com/macro-inc/macro/pull/13238) created the CRM Trash for mailbox removals only; pipelines
  were never part of it.
- [#809](https://github.com/macro-inc/macro-internal/pull/809) added record deletions to the same Trash; its restore rules are
  the precedent for permissions and wording here.
- [#904](https://github.com/macro-inc/macro-internal/pull/904): a restore must re-read the pipeline caches it affects, or rows
  stay stale until reload; this restore refreshes the live list too.
- [#517](https://github.com/macro-inc/macro-internal/pull/517) set the "Trash" confirmation wording that promised the Trash.

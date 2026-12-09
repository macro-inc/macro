---
pr: 278
title: "fix(crm): sort pipeline records alphabetically by display name"
date: 2026-12-09
area: "crm"
crates:
  - "databases_core"
  - "databases_outbound"
  - "crm_core"
  - "crm_outbound"
  - "crm_inbound"
  - "backend_integration_tests"
  - "web"
  - "docs"
paths:
  - ".sqlx/query-57e8d80d2a3d1a3ff8387e106c8e784ed7d34bf7d82c89a7e78643a63e0523d6.json"
  - ".sqlx/query-601cdef2123ec8a9f701a20787374b7eabd1b7b7da7096cd68020284d8bf3cdb.json"
  - ".sqlx/query-8e67608c5618d4a45053b1dace52c6817c7a2a22b767b60a243d9608fe63975a.json"
  - ".sqlx/query-bcf00f39198c7d9d02604b5ecf8e30f80c7163aafdd9d1d2e013291b0952e828.json"
  - ".sqlx/query-c7db4920db157fa16e1a1984d08c081ec18a6f1489bf345f6586459cbb415246.json"
  - ".sqlx/query-dfa3abea16a6275e6a0702bc9abc73b3c180da547f1eee8b2d8c7e3fd241952f.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/contact-edit.test.ts"
  - "apps/web/src/features/crm/queries/contact-edit.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/merges.test.ts"
  - "apps/web/src/features/crm/queries/merges.ts"
  - "apps/web/src/features/crm/queries/pipeline-record-previews.test.ts"
  - "apps/web/src/features/crm/queries/pipeline-record-previews.ts"
  - "apps/web/src/features/crm/queries/visibility-refresh.test.ts"
  - "apps/web/src/features/crm/queries/visibility-refresh.ts"
  - "crates/databases/crm/AGENTS.md"
  - "crates/databases/crm/core/src/pipeline_workflows.rs"
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/databases/crm/core/src/pipelines/activity.rs"
  - "crates/databases/crm/core/src/pipelines/records.rs"
  - "crates/databases/crm/inbound/src/pipeline_workflows.rs"
  - "crates/databases/crm/outbound/src/pipelines.rs"
  - "crates/databases/crm/outbound/src/pipelines/company_sort_ranks.sql"
  - "crates/databases/crm/outbound/src/pipelines/contact_sort_ranks.sql"
  - "crates/databases/databases/AGENTS.md"
  - "crates/databases/databases/core/src/service/storage.rs"
  - "crates/databases/databases/core/src/service/storage/query.rs"
  - "crates/databases/databases/core/src/storage.rs"
  - "crates/databases/databases/outbound/src/pg_databases_repo/test/storage_reads.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows/sort_race.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/activity.rs"
  - "postmortems/2026/2026-12-09-pr278-sort-pipeline-records-alphabetically-by-display-name.md"
severity: user-facing
source: written
---

# fix(crm): sort pipeline records alphabetically by display name

[#278](https://github.com/macro-inc/macro-internal/pull/278).

## Symptom

Sorting a CRM company or contact pipeline by its primary **Company** or **Contact** column in Table view, Board view, or a saved view ordered entries by record creation order rather than alphabetically by display name, and editing a record's name, domain, email, or visibility left open pipeline views in their old order. Calling `POST /crm/pipelines/{id}/entries/find` with a `Company` or `Contact` sort key left entries in row-position order.

## Root cause

CRM pipeline rows store only `PropertyValue::EntityRef` cells holding the referenced company or contact UUIDv7 string, not the record's viewer-resolved display name. In `databases_core::service::storage::query::rows`, `PropertyValue::EntityRef` maps to `database_sql_engine::Cell::Entities(vec![entity_id])`, which `database_sql_engine::fold::sort` orders lexicographically by raw UUIDv7 string (`019...`). In `PipelineWorkflowServiceImpl::find`, sorting read `value_of(entry, &field.name)` from `entry.fields`, which omits the primary record field (stored separately on `entry.record`), comparing `None` against `None` for every entry. On the frontend, moving CRM record mutations onto normalized GraphQL row effects left REST-backed TanStack pipeline row and `pipelineRecordPreview` queries uninvalidated after company and contact mutations.

## Fix

Added a default no-op `sort_columns` / `sort_ranks` hook on `StorageRowProjection` in `databases_core` (leaving `NoStorageProjection`, `PgViewRows`, filters, returned cells, and generic Macro database entity-column ordering unchanged). `CompanyActivity` supplies viewer-authorized ascending `DENSE_RANK()` values for every surviving distinct record from `PgPipelineRepo::record_sort_ranks_in` (executed in one PK-fenced query on the live-pipeline `FOR SHARE` guard connection after `request.query.filter`, with a 5s `statement_timeout` and 15s `ProjectionBudget` matching `databases_core::storage_rows_projected`'s unbounded row scan), ordering companies by `COALESCE(custom_name, directory.name, primary_domain)` and contacts by `COALESCE(name, email)` under `lower(...) COLLATE "und-x-icu"` while omitting unreadable, archived-for-member, owner-private, deleted, and unnamed records so they sort last in both directions without leaking names or relative ranks. Updated `PipelineWorkflowServiceImpl::find` to read resolved `PipelineRecord` payloads and ascending display-name ranks from one `REPEATABLE READ READ ONLY` snapshot via `PipelineService::ranked_row_records`, aligned `PipelineRepo::record_names` with alias resolution, owner-only private visibility, and a 5s `statement_timeout`, and added `invalidatePipelineRecordQueries` in `apps/web` to refresh sorted pipeline rows and affected `pipelineRecordPreview` entries on record rename, domain, email, visibility, and merge commits.

## How it was found

A user report noted that alphabetical sorting by company name was not working; trace inspection and a local dev walk across CRM surfaces localized the failure to pipeline record-column sorting and `entries/find`.

## Prevention

Added backend integration tests in `crates/testing/backend_integration_tests/tests/crm/pipelines/activity.rs` and `crates/testing/backend_integration_tests/tests/crm/pipeline_workflows.rs` covering company and contact pipeline sorting across Table and Board views, saved views, 500-row cursor pagination, pipelines exceeding 5,000 distinct records (`company_column_sorts_every_record_beyond_five_thousand_distinct_entries`), renames, `entries/find` ascending and descending, and trailing placement of hidden, private, cross-team, deleted, and unnamed records without cell/rank leaks; added `generic_database_entity_column_sorts_by_entity_id_with_empty_last` in `databases_outbound` verifying generic Macro databases remain unchanged; and added frontend unit tests in `pipeline-record-previews.test.ts`, `visibility-refresh.test.ts`, `contact-edit.test.ts`, and `merges.test.ts`.

## Prior art

- [#14730](https://github.com/macro-inc/macro/pull/14730) (`postmortems/2026/2026-12-08-pr14730-sort-company-pipelines-by-last-interaction.md`): introduced `StorageRowProjection` so viewer-authorized CRM values participate in pipeline sorting and filtering before 500-row cursor paging without persisting viewer-specific cells.
- [#12614](https://github.com/macro-inc/macro/pull/12614): established `PipelineRepo::record_names` and per-`(pipeline, record)` `pipelineRecordPreview` caching so pipeline View grants resolve referenced record names without requiring team-wide CRM access while hiding archived records from plain members.
- [#12535](https://github.com/macro-inc/macro/pull/12535): defined CRM alphabetical display-name ordering (`custom_name` -> `directory.name` -> `primary_domain` for companies; `name` -> `email` for contacts) under `lower(...) COLLATE "und-x-icu"` with `OFFSET 0`-fenced `LATERAL` lookups and unnamed records sorting last in both directions.
- [#14744](https://github.com/macro-inc/macro/pull/14744) (`postmortems/2026/2026-12-08-pr14744-let-agents-sort-saved-pipeline-views.md`): allowed saved pipeline views and workflow tools to sort by any pipeline field name, including the primary Company/Contact record field.
- [#14905](https://github.com/macro-inc/macro/pull/14905) (`postmortems/2026/2026-12-08-pr14905-resolve-archived-companies-for-admins-on-exact-id-soup-reads.md`): fenced exact-ID company reads behind `OFFSET 0` while restricting archived records to team admins and owners.
- [#12519](https://github.com/macro-inc/macro/pull/12519) (`postmortems/2026/2026-12-01-pr12519-return-soup-rows-from-entity-crm-appearance-and.md`): moved CRM record edits onto GraphQL normalized-cache row effects, requiring explicit invalidation for REST-backed TanStack queries outside Soup.
- [#14100](https://github.com/macro-inc/macro/pull/14100) (`postmortems/2026/2026-12-05-pr14100-preserve-uncopied-company-deal-values.md`): cancelled in-flight reads before invalidating pipeline queries during CRM visibility changes.
- [#12145](https://github.com/macro-inc/macro/pull/12145) (`postmortems/2026/2026-11-25-pr12145-open-a-merged-contact-s-old-link-at-the-contact.md`): invalidated per-surface record caches across merged source and survivor IDs.

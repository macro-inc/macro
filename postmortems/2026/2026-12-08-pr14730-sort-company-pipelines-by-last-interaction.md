---
pr: 14730
title: "fix(crm): sort company pipelines by last interaction"
date: 2026-12-08
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "databases_core"
  - "complete_graph"
  - "graphql_crm"
  - "macro_db_client"
  - "backend_integration_tests"
  - "docs"
  - "web"
paths:
  - ".sqlx/query-05ce134cdb1580297703eedf75f96d42b9648faccd323856d55777394b699d5b.json"
  - ".sqlx/query-20bc17f153218880b2ad89b8f157bd087020d9bf73c2b8156e450e9b5108cbbb.json"
  - ".sqlx/query-76beffddab88647a4ac778cb8d063a2e496d1a04d272c25d37d8ee3204894765.json"
  - ".sqlx/query-77cf739f0345739e4611385cb082de88be4f7e1315dcca516e0a006172112253.json"
  - ".sqlx/query-eb26691d54db77ab31f7606733ac770e386bd7eb2c7c113bc6798ad0826d68ed.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "crates/databases/crm/core/AGENTS.md"
  - "crates/databases/crm/core/Cargo.toml"
  - "crates/databases/crm/core/src/crm_transfer/test.rs"
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/databases/crm/core/src/pipelines/activity.rs"
  - "crates/databases/crm/core/src/pipelines/activity/test.rs"
  - "crates/databases/crm/core/src/pipelines/requirements.rs"
  - "crates/databases/crm/core/src/pipelines/test.rs"
  - "crates/databases/crm/outbound/src/pipelines.rs"
  - "crates/databases/crm/outbound/src/pipelines/company_activity.sql"
  - "crates/databases/databases/core/AGENTS.md"
  - "crates/databases/databases/core/src/service/storage.rs"
  - "crates/databases/databases/core/src/service/storage/query.rs"
  - "crates/databases/databases/core/src/storage.rs"
  - "crates/macro_db/macro_db_client/migrations/20261208080749_crm_pipeline_last_activity_column.sql"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/activity.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/entries.rs"
  - "docs/agent-guide/crm.md"
  - "crates/databases/crm/core/src/pipeline_workflows.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record.rs"
  - "crates/graphql/graphql_crm/src/mutations/pipeline_import.rs"
  - "crates/graphql/graphql_crm/src/test.rs"
  - "crates/testing/backend_integration_tests/tests/crm/company_deal_copy.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows.rs"
severity: user-facing
source: written
---

# fix(crm): sort company pipelines by last interaction

[#14730](https://github.com/macro-inc/macro/pull/14730).

## Symptom

Company pipelines did not offer the Last Interaction value shown in Companies, so their records could not be sorted or filtered by it.

## Root cause

Tracked pipeline schemas only provisioned editable fields. The storage query engine read persisted cells and had no host projection for the company's interaction timestamp before filtering, sorting, and paging.

## Fix

Provision a read-only Date field for company pipelines and project authorized company timestamps into queries—before filtering, sorting, and paging when a query uses activity (or a formula depending on it), and onto returned rows only for display-only and direct-row reads. Denied records supply no value. Older pipelines append the field under their existing write lock, atomically with a stable marker; failed upgrades leave reads available. The marker survives deletion, and existing custom fields retain their names and values.

Review also found two read-boundary gaps: a failed lazy upgrade could keep a stale
column marker after another reader committed, and derived columns retained their
empty stored values after activity projection. Reads now refresh an absent marker
under the final guard and recompute dependent formulas in memory on full-query,
page-only, retained-row and direct-row paths. The regression covers nested
formulas, denied values and the absence of persisted viewer-specific cells.

Imported custom fields keep their names; the computed field chooses an unused
suffix after all import columns are known. Replay checks (including GraphQL
import collision confirmation) and update before/after field comparisons read
guarded stored cells so an activity lookup cannot fail edits or committed
operations, and contention during post-update readback maps to a storage error
rather than a retryable edit failure.

## How it was found

A customer report prompted inspection of pipeline defaults, CRM interaction storage, and storage query evaluation.

## Prevention

Integration regressions cover sorting and filtering across a page boundary, empty values for denied CRM/private/hidden records, concurrent first reads, upgrade write failures, rename/delete behavior, rejected cell writes, and custom-field name collisions. Creation tests check that only company pipelines receive the nullable appended field and preserve imported names that collide case-insensitively. A stored-read regression injects an unavailable activity source and verifies that replay reads and writable-field pipeline updates remain usable. Additional regressions bound display-only and retained-row projection to returned rows and cancel in-flight lookups under one request deadline. Multi-pipeline entry regressions verify that the same company value is projected into each pipeline’s own read-only field.

## Prior art

- #13961: preserve pipeline view settings independently of schema refresh.
- #7759: repair copied pipeline column positions; append through shared typed storage operations.
- #12083: include columns still being created; serialize schema changes and preserve table versions.

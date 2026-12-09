---
pr: 14454
title: "fix(crm): include merged history in record activity"
date: "2026-12-07"
area: "crm"
crates:
  - "activity"
  - "entity_access"
  - "database_sql_runner"
  - "backend_integration_tests"
  - "docs"
paths:
  - ".sqlx/query-2adda9be3b6cfc58230c492316ac03d4b52ca0afb932c0256f6d525c111f73f1.json"
  - ".sqlx/query-640b36169b7701f2fc4499ac7495a8a31a5fd5f9e9c2d15eb9cf22b7aa2c53cc.json"
  - ".sqlx/query-a86929207a68ae2cc608272c62da0c16561ee3323d5cbcd81c88507f4cbc6c5f.json"
  - ".sqlx/query-c60cb0852d7f107c11431e2f6d074308acc54c7468f473beb6818843e8c315b3.json"
  - "Cargo.lock"
  - "apps/docs/AGENTS.md"
  - "apps/docs/product/crm.mdx"
  - "crates/databases/database_sql/database_sql_runner/AGENTS.md"
  - "crates/databases/database_sql/database_sql_runner/core/AGENTS.md"
  - "crates/databases/database_sql/database_sql_runner/core/src/view_only.rs"
  - "crates/entities/access/entity_access/AGENTS.md"
  - "crates/entities/access/entity_access/core/AGENTS.md"
  - "crates/entities/access/entity_access/core/src/models.rs"
  - "crates/entities/access/entity_access/core/src/ports.rs"
  - "crates/entities/access/entity_access/core/src/service.rs"
  - "crates/entities/access/entity_access/core/src/service/test.rs"
  - "crates/entities/access/entity_access/outbound/AGENTS.md"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/crm_history.rs"
  - "crates/search/feeds/activity/AGENTS.md"
  - "crates/search/feeds/activity/core/AGENTS.md"
  - "crates/search/feeds/activity/core/src/ports.rs"
  - "crates/search/feeds/activity/core/src/visible_reads.rs"
  - "crates/search/feeds/activity/outbound/AGENTS.md"
  - "crates/search/feeds/activity/outbound/src/entity_access_audience.rs"
  - "crates/search/feeds/activity/outbound/src/pg_activity_repo.rs"
  - "crates/search/feeds/activity/outbound/src/pg_activity_repo/entity_preview.rs"
  - "crates/search/feeds/activity/outbound/src/pg_activity_repo/entity_preview.sql"
  - "crates/testing/backend_integration_tests/AGENTS.md"
  - "crates/testing/backend_integration_tests/Cargo.toml"
  - "crates/testing/backend_integration_tests/tests/crm/http/company_aliases.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/member_access.rs"
  - "docs/agent-guide/activity.md"
  - "postmortems/2026/2026-12-07-pr14454-include-merged-history-in-record-activity.md"
severity: user-facing
source: written
---

# fix(crm): include merged history in record activity

[#14454](https://github.com/macro-inc/macro/pull/14454), opened 2026-12-07.

## Symptom

After merging people or companies, the kept record's Activity panel showed the merge and its own earlier changes but omitted the merged-away record's earlier changes.

## Root cause

The panel's batched `entity_activity` reader selected only the requested current ID. Merges retain activity rows under retired IDs. The earlier feed/session fix resolved those IDs for visibility but did not expand the record panel's source IDs.

## Fix

Authorize the exact requested record, then ask the entity-access owner for its retired history sources. Read and limit the combined history in SQL, ordered by timestamp and event ID, while preserving stored events and private-property filtering. The existing alias machinery keeps labels and links consistent with feeds; company and person history stay on their respective kept records. Bound indexed reads with transaction-local timeouts.

## How it was found

Tracing the shared record Activity reader exposed the exact-ID predicate. A dev reproduction created throwaway people and companies, changed a property, merged them, and confirmed the kept panels lacked that earlier change. The Postgres regression fails with the previous reader and passes with the fix.

## Prevention

`merged_panel_history` covers both entity kinds, multiple retired sources, tied timestamps, the combined preview limit, preserved values and IDs, exact current authorization, archived records, another team, revoked CRM access, and private properties. Existing session tests retain user and team-bot coverage. Realistic fresh/stale-statistics plans verify indexed alias and bounded activity reads. The panel has no paging cursor; native feed cursors are unchanged.

## Prior art

- [#14433](https://github.com/macro-inc/macro/pull/14433): merged CRM history uses the current record's visibility while retaining original event identity; this reader had not adopted that rule.
- [#12145](https://github.com/macro-inc/macro/pull/12145): old contact links resolve to the kept contact before authorization; retired IDs themselves grant nothing.
- [#13795](https://github.com/macro-inc/macro/pull/13795): Team CRM activity must follow current CRM permission, archive, and team boundaries with indexed reads.
- [#14010](https://github.com/macro-inc/macro/pull/14010): entity access does not expose private property history; retain definition visibility filtering.

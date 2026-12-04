---
pr: 10774
title: "fix(databases): name a new database's first table"
date: 2026-11-14
area: "databases"
crates:
  - "ai_tools"
  - "database_webhooks"
  - "databases"
  - "databases_sql"
  - "forms"
  - "sdk"
  - "sdk-mcp"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createDatabaseRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createDatabaseRequestFirstTable.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai_tools/src/import_workspace.rs"
  - "crates/database_webhooks/src/wiring/test.rs"
  - "crates/databases/src/domain/models.rs"
  - "crates/databases/src/domain/service.rs"
  - "crates/databases/src/domain/service/test.rs"
  - "crates/databases/src/domain/service/test/databases.rs"
  - "crates/databases/src/domain/service/test/discovery.rs"
  - "crates/databases/src/domain/service/test/domain_events.rs"
  - "crates/databases/src/domain/service/test/duplicate.rs"
  - "crates/databases/src/domain/service/test/ops.rs"
  - "crates/databases/src/domain/service/test/rename_column.rs"
  - "crates/databases/src/domain/service/test/row_writes.rs"
  - "crates/databases/src/domain/service/test/tables.rs"
  - "crates/databases/src/inbound/axum_router.rs"
  - "crates/databases/src/outbound/entity_access_creators/test.rs"
  - "crates/databases/src/outbound/entity_access_directory/test.rs"
  - "crates/databases/src/outbound/pg_databases_repo.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/apply_ops.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/derived_cells.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/entity_split.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/journal.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/reorder_tables.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/row_ids.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/schema_ops.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/team_share.rs"
  - "crates/databases/src/outbound/pg_starter/test.rs"
  - "crates/databases_sql/src/service/schema.rs"
  - "crates/forms/src/domain/service/create.rs"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/databases/database.ts"
  - "packages/sdk/src/entities/databases/namespace.ts"
  - "packages/sdk/src/macro.ts"
  - "packages/sdk/tests/databases.test.ts"
severity: user-facing
source: backfilled
---

# fix(databases): name a new database's first table

[#10774](https://github.com/macro-inc/macro/pull/10774), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

Every new database starts with an empty "Table 1". An agent that built its own tables added them beside it, so the database kept a blank first tab, and opened on it.

## Fix

- `POST /databases` takes an optional `firstTable` name for the starter table (validated like any table name); `CreateDatabase.first_table` carries it, "Table 1" when omitted.
- SDK: `macro.databases.create({ name, firstTable })`; the method doc and the databases guide tell agents to name the table they are about to fill and build into it.
- The SQL `CREATE DATABASE` reply tells the agent to rename the starter table instead of creating another beside it.
- Regenerated the storage OpenAPI spec and clients (web and SDK) and the sdk-mcp snapshots.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/databases.test.ts`

## Prior art

_not recorded_

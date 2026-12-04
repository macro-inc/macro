# databases

## What it is

The core of the Databases feature, also underlying CRM and Forms storage: tables
of typed rows whose cells are entity properties, behind a hexagonal service with
Axum, agent-tool and Postgres adapters.

## Start here

- `README.md`: the ops contract (`POST /databases/{id}/ops`), the storage vs.
  app-entity split, and a review map of every module.
- `src/domain/service.rs` + `src/domain/ports.rs`: orchestration and ports.
- `src/domain/models.rs`: `Database`, `DatabaseStorage`, typed ops and results.
- `src/domain/service/project_creation.rs`: resumable owner-only creation with
  caller-reserved ids.
- `src/domain/sharing.rs`: channel grants and the team share.
- `src/outbound/pg_databases_repo.rs`: storage.

## Scope

- Owns: database, table, column, row, view and saved-query persistence, the ops
  batch API, sharing, duplication and the `database_entities` app layer.
- Not here: the SQL grammar → `crates/database_sql` (also wasm); the agent SQL
  adapter over these ops → `crates/databases_sql`; webhooks →
  `crates/database_webhooks`.

## Boundaries

- Depends on: `entity_access`, `entity_access_db_utils`,
  `share_permission_db_utils`, `properties`, `macro_event_broker`,
  `connection_gateway_client`, `entity_mutation`.
- Used by: `databases_sql`, `crm` and `forms` (through `DatabaseStorage`, with no
  `database_entities` row), `database_webhooks`, `ai_tools`, `complete_graph`;
  the document storage service mounts `src/inbound/axum_router.rs`.

## Recipes

- Add an op kind: `crates/models_databases` → `src/domain/service/ops/` →
  `src/outbound/pg_databases_repo.rs` → the README's op/result tables.
- Give a new host storage: `DatabaseStorage::create_storage` /
  `apply_storage_writes` (feature `postgres`); add a `database_entities` row only
  if the host needs Soup discovery, sharing and trash.

## Checks

- `cargo test -p databases --features
  postgres,inbound,ai_tools,gateway,entity_mutation` (`SQLX_OFFLINE` unset;
  needs a migrated local MacroDB).

## Gotchas

- `databases` (storage) and `database_entities` (name, owner, trash) are separate
  by design; a host can use one without the other.
- Column type changes convert every value or refuse with the misfit count; never
  silently drop data. Number ↔ Percentage never rescales cells.
- Table deletes and `delete_database` retry deadlock aborts
  (`pg_conflict_retry`); other batches run once.
- `apply_storage_ops_in` writes in the caller's transaction; on any error the
  caller rolls back.
- Hosts authorize the database through their own entity before
  `storage_view_positions`.
- A duplicate rewrites ids in column configs, views, card positions and option
  or row references, never in text, and stays outside any folder.
- Filing in a folder is owner-only and swaps folder-inherited grants in the same
  transaction. Owner-only creations never inherit folder grants
  (`project_team_link_access_to_filed_databases_and_documents`).
- Sharing has channel grants and a team share, no share link; only the actual
  owner changes the team share.
- REST creates attribute to the SDK token's `agent_id`, but access checks still
  run as the plain user.
- Webhook creation refuses programs and bots: its URL is a lasting secret that
  writes rows as its creator.
- `rows_referencing` starts from the GIN reference index and checks grants only
  on databases holding a match.

## Related

- Skill: `database-core`
- Rules: `.agents/rules/rust/db.md`, `.agents/rules/rust/architecture.md`

# databases

## What it is

The core of the Databases feature (also underlies CRM and Forms storage):
tables of typed rows whose cells are entity properties, behind a hexagonal
service with Axum, agent-tool and Postgres adapters.

## Start here

- `README.md`: the op/result contract (`POST /databases/{id}/ops`), the
  `databases`/`database_entities` storage-vs-app-entity split, and a review map
  of every module.
- `src/domain/service.rs` + `src/domain/ports.rs`: orchestration and the ports
  adapters implement. `DatabaseLifecycleReads` exposes only existence/trash
  facts to trusted backend hosts, independently of viewer permissions.
- `src/domain/models.rs`: `Database`, `DatabaseStorage`, typed ops/results.
- `src/domain/service/project_creation.rs`: `DatabasesProjectService::create_database_in_project`
  takes a caller-reserved database id and creates atomically inside an owner-access project. Import sharing is reviewed
  per database: this API deliberately grants only its owner and does not inherit
  folder grants; apply the reviewed database sharing separately. Ordinary moves
  retain their existing grant-inheritance behavior. `create_database_with_id`
  supports the same resumable owner-only create at top level; replays require
  the same owner and filing and never revive trash. Reserved creations also
  derive starter table/title-column identities with `FirstTableIds::for_database`;
  retries resolve those exact ids rather than selecting the first table. A folder's link-only default
  grants neither an owner-only filed database nor an owner-only document access;
  `project_team_link_access_to_filed_databases_and_documents` exercises this.

- `set_appearance` updates `database_entities` presentation under Edit access, preserving content dates and committing history-only activity in the same transaction.
- `src/domain/service/references.rs`: `DatabaseReferenceReads::rows_referencing`,
  the rows of live databases the viewer holds a grant on whose cells (in a
  column of their table) reference an entity, for a project's Referenced by.
  It starts from the references (`pg_databases_repo/references.rs`, through
  `idx_ep_database_row_references_gin`) and checks a grant only on the
  databases that hold a match; CRM pipelines have no `database_entities` row
  and are read by `crm` instead.

## Scope

- Owns: database/table/column/row/view/saved-query persistence, the typed ops
  batch API, sharing, provisioning, duplication, and the `database_entities`
  app-entity layer.
- Not here: the SQL grammar agents and the console compile → `crates/database_sql`
  (pure parse/resolve/fold engine, also runs in wasm); the agent-facing SQL
  adapter that runs that engine over this crate's ops and Soup →
  `crates/databases_sql`.

## Boundaries

- Depends on: `entity_access` (permission scoping), `entity_access_db_utils` and
  `share_permission_db_utils` (channel grants and the team share), `properties` (cell values),
  `macro_event_broker`/`macro_event_topics` (change notifications),
  `connection_gateway_client` (liveness), `entity_mutation`
  (rename/move/duplicate/trash/restore).
- Used by: `databases_sql` (agent SQL), `crm` and `forms` (own storage via
  `DatabaseStorage`, no `database_entities` row), `database_webhooks` and
  `database_syncs` (write as their creator, re-checked through the
  `CreatorAccess` port and its `outbound::entity_access_creators` adapter), `ai_tools`, `complete_graph`,
  `graphql_crm`. The document storage service mounts `src/inbound/axum_router.rs`.

## Recipes

- Add a new op kind: `models_databases` (op/result shape) → `src/domain/service/ops/`
  (per README's review map) → `src/outbound/pg_databases_repo.rs` → add a row to
  the README's op/result tables.
- Add a Postgres-backed read/write path for a new host (like CRM/forms): use
  `DatabaseStorage::create_storage`/`apply_storage_writes` via the `postgres`
  feature; do not add a `database_entities` row unless the host needs Soup
  discovery, sharing, and trash semantics.

## Checks

- `cargo test -p databases --features postgres,inbound,ai_tools,gateway,entity_mutation`
  (`SQLX_OFFLINE` unset; needs a migrated local MacroDB).

## Gotchas

- `DatabasesSyncWrites::apply_sync_ops` is the synced tables' write path: it
  does not log its errors (a refusal quotes source values), and with a
  `SyncWriteFence` its transaction also runs `database_sync_fenced_write`
  (owned by `crates/database_syncs`'s migration) after the database lock;
  `WritesOutcome::SyncLeaseLost` / `DatabaseError::SyncLeaseLost` mean
  nothing was written.

- `DatabaseStorageTransactions::apply_storage_ops_in` plans a storage batch
  from committed state and writes it in a consumer's own transaction, with the
  usual locks, versions and journal (the CRM merge moves pipeline cells this
  way). Any error may leave part of the batch in that transaction, so the
  caller rolls back; only a moved schema, checked before any write, replans.
- `POST /databases` and `POST /databases/{id}/duplicate` attribute the
  creation to the SDK token's `agent_id` (code mode, `agent_attribution`), like
  the native tool, so channel delivery shares a database an agent makes; access
  checks still run as the plain user (`viewer_of`).
- Hosts authorize the database through their own entity before calling
  `storage_view_positions`; the operation also checks database, table and view
  membership.
- `list_databases` marks each database an artifact keeps
  (`kept_by_artifact`, read from `artifacts.database_id`, which
  `crates/artifacts` owns and writes) so Drive can leave it out; nothing else
  here reads that table.
- `DatabaseRowWrites::apply_row_ops` is `apply_ops` for a host that accepts
  row changes for a database it keeps from people whose own grant would not
  let them write it (an artifact at "Can use"): the host authorizes through
  its own entity and passes an internal receipt, as forms do; any op that is
  not a row insert, update or delete (adding a select option included)
  refuses the batch.
- A duplicate copies everything or, with `DuplicateContents::Structure`
  (an artifact's remix), tables, columns, options and views with no rows,
  cells or card places. Saved queries stay behind unless the caller names
  them to `duplicate_queries`, which copies only those saved against the
  source, scoped to a copy their new creator can see.
- A duplicate rewrites IDs while walking each column config, view and card
  position as JSON. Cells are rewritten only in their option and row references,
  never in text. Copy saved appearance into the duplicate's app entity in the
  same transaction as storage and grants; keep the copy outside any folder.
- `databases` (core storage) and `database_entities` (app identity: name,
  owner, trash) are separate tables by design; a host can use one without the
  other (see README "Storage and app entities").
- Column type changes must convert every value or refuse with the misfit count;
  never silently drop data outside an explicit delete. Percentage is Number
  storage plus placement config; Number↔Percentage does not convert or rescale
  cells.
- Filing in a folder (`database_entities.project_id`, `MoveEntity`): owner
  only; the repository swaps the folder-inherited `entity_access` rows in the
  same transaction (`entity_access_db_utils::project_grants`), after
  `refuse_filing` checks the new folder against the rows it holds. Trashing or
  purging the folder returns the database to the root without the folder's
  grants; trashing goes through `PgDatabaseFolders`, which the projects
  domain reaches through its `FiledItemsUnfiler` port.
- Sharing (`src/domain/sharing.rs`): channel grants and a team share; no share
  link. The team share's state lives in a `SharePermission` row that
  `database_entities.share_permission_id` points at, made the first time the
  owner sets it, and its grant is a team-source `entity_access` row that rows,
  listing and Soup read like any other. Only the actual owner may change it.

## Related

- Skill: `database-core` · Rules: `.agents/rules/rust/db.md`,
  `.agents/rules/rust/architecture.md`

- Creating a database webhook (`POST /databases/{id}/webhooks`, `crates/database_webhooks`) refuses an agent's program or a bot (403): its URL is a lasting secret that writes rows as its creator.

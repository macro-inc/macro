# crates/databases

## What it is

Databases and their neighbours: the database domain, the SQL engine (`database_sql_engine`, also built to wasm for the browser) and its Postgres runner (`database_sql_runner`), webhooks, forms, custom properties and system properties, saved views, and CRM, which is built on databases.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

- `databases/README.md`: the op/result contract (`POST /databases/{id}/ops`), the
  `databases`/`database_entities` storage-vs-app-entity split, and a review map
  of every module.
- `databases/src/domain/service.rs` + `databases/src/domain/ports.rs`: orchestration and the ports
  adapters implement. `DatabaseLifecycleReads` exposes only existence/trash
  facts to trusted backend hosts, independently of viewer permissions.
- `databases/src/domain/models.rs`: `Database`, `DatabaseStorage`, typed ops/results.
- `databases/src/domain/service/project_creation.rs`: `DatabasesProjectService::create_database_in_project`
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

## Crates

| Crate | What it is |
| --- | --- |
| [`crm`](crm/AGENTS.md) | Part of CRM (Sales): a hexagonal crate for companies, contacts, and pipelines (including the legacy-CRM → Sales migration), plus the AI tools/HTTP/GraphQL surfaces over … |
| [`crm/core`](crm/core/AGENTS.md) (package `crm_core`) | Part of `crm`: the domain: models, ports and services. No I/O. |
| [`crm/inbound`](crm/inbound/AGENTS.md) (package `crm_inbound`) | Part of `crm`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`crm/outbound`](crm/outbound/AGENTS.md) (package `crm_outbound`) | Part of `crm`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`database_sql_engine`](database_sql_engine/AGENTS.md) | Part of the Databases feature: the SQL subset agents and the console use to read and write Macro databases. |
| [`database_sql_runner`](database_sql_runner/AGENTS.md) | Part of the Databases feature: runs the `database_sql_engine` engine over Macro databases for agents and authenticated HTTP clients, alongside the browser's direct … |
| [`database_sql_runner/core`](database_sql_runner/core/AGENTS.md) (package `database_sql_runner_core`) | Part of `database_sql_runner`: the domain: models, ports and services. No I/O. |
| [`database_sql_runner/inbound`](database_sql_runner/inbound/AGENTS.md) (package `database_sql_runner_inbound`) | Part of `database_sql_runner`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`database_sql_wasm`](database_sql_wasm/AGENTS.md) | The browser build of `database_sql_engine` (the database SQL engine the web app runs in the browser). |
| [`database_webhooks`](database_webhooks/AGENTS.md) | Secret webhook URLs that insert validated rows with their creator's current access. |
| [`databases`](databases/AGENTS.md) | The core of the Databases feature (also underlies CRM and Forms storage): tables of typed rows whose cells are entity properties, behind a hexagonal service with Axum … |
| [`databases/core`](databases/core/AGENTS.md) (package `databases_core`) | Part of `databases`: the domain: models, ports and services. No I/O. |
| [`databases/inbound`](databases/inbound/AGENTS.md) (package `databases_inbound`) | Part of `databases`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`databases/outbound`](databases/outbound/AGENTS.md) (package `databases_outbound`) | Part of `databases`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`forms`](forms/AGENTS.md) | Backs the Forms feature: questionnaires that are views of a database table. |
| [`forms/core`](forms/core/AGENTS.md) (package `forms_core`) | Part of `forms`: the domain: models, ports and services. No I/O. |
| [`forms/inbound`](forms/inbound/AGENTS.md) (package `forms_inbound`) | Part of `forms`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`forms/outbound`](forms/outbound/AGENTS.md) (package `forms_outbound`) | Part of `forms`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`properties`](properties/AGENTS.md) | Part of the Databases and CRM features. |
| [`properties/inbound`](properties/inbound/AGENTS.md) (package `properties_inbound`) | Part of `properties`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`properties/core`](properties/core/AGENTS.md) (package `properties_core`) | Part of `properties`: the domain: models, ports and services. No I/O. |
| [`properties/outbound`](properties/outbound/AGENTS.md) (package `properties_outbound`) | Part of `properties`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`properties_service`](properties_service/AGENTS.md) | Part of the Databases and CRM features. |
| [`saved_views`](saved_views/AGENTS.md) |  |
| [`saved_views/core`](saved_views/core/AGENTS.md) (package `saved_views_core`) | Part of `saved_views`: the domain: models, ports and services. No I/O. |
| [`saved_views/outbound`](saved_views/outbound/AGENTS.md) (package `saved_views_outbound`) | Part of `saved_views`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`system_properties`](system_properties/AGENTS.md) | Part of the shared properties feature — database operations for system-managed properties: predefined properties (e.g. |
| [`system_properties/core`](system_properties/core/AGENTS.md) (package `system_properties_core`) | Part of `system_properties`: the domain: models, ports and services. No I/O. |
| [`system_properties/outbound`](system_properties/outbound/AGENTS.md) (package `system_properties_outbound`) | Part of `system_properties`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`database_syncs`](database_syncs/AGENTS.md) | Keeps tables in sync with Granola and Notion. |
| [`database_syncs/core`](database_syncs/core/AGENTS.md) (package `database_syncs_core`) | Models, ports and services. |
| [`database_syncs/inbound`](database_syncs/inbound/AGENTS.md) (package `database_syncs_inbound`) | Adapters that drive the core. |
| [`database_syncs/outbound`](database_syncs/outbound/AGENTS.md) (package `database_syncs_outbound`) | Adapters that implement the core ports. |

## Recipes

- Add a crate here: create `crates/databases/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.

- Add a new op kind: `databases_types` (op/result shape) → `databases/src/domain/service/ops/`
  (per databases README's review map) → `databases/src/outbound/pg_databases_repo.rs` → add a row to
  the databases README's op/result tables.
- Add a Postgres-backed read/write path for a new host (like CRM/forms): use
  `DatabaseStorage::create_storage`/`apply_storage_writes` via the `postgres`
  feature; do not add a `database_entities` row unless the host needs Soup
  discovery, sharing, and trash semantics.

## Checks

- `cargo test -p databases --features postgres,inbound,ai_tools,gateway,entity_mutation`
  (`SQLX_OFFLINE` unset; needs a migrated local MacroDB).

## Gotchas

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
- Sharing (`databases/src/domain/sharing.rs`): channel grants and a team share; no share
  link. The team share's state lives in a `SharePermission` row that
  `database_entities.share_permission_id` points at, made the first time the
  owner sets it, and its grant is a team-source `entity_access` row that rows,
  listing and Soup read like any other. Only the actual owner may change it.

## Related

- Skill: `database-core` · Rules: `.agents/rules/rust/db.md`,
  `.agents/rules/rust/architecture.md`

- Creating a database webhook (`POST /databases/{id}/webhooks`, `crates/databases/database_webhooks`) refuses an agent's program or a bot (403): its URL is a lasting secret that writes rows as its creator.

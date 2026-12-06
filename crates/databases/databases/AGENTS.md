# databases

Core of the Databases feature, also underlying CRM and Forms storage: tables of
typed rows whose cells are entity properties. [README](README.md) has the ops
contract (`POST /databases/{id}/ops`), the storage vs. app-entity split and a
module map. SQL grammar is `crates/databases/database_sql/database_sql_engine`; the agent SQL adapter is
`crates/databases/database_sql/database_sql_runner`; webhooks are `crates/databases/database_webhooks`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md).

## Checks

- `cargo test -p databases_core -p databases_inbound -p databases_outbound -p databases_cli --features
  postgres,inbound,ai_tools,gateway,entity_mutation` (`SQLX_OFFLINE` unset;
  migrated local MacroDB).

## Gotchas

- `databases` (storage) and `database_entities` (name, owner, trash) are
  separate by design. CRM and Forms use `DatabaseStorage` with no
  `database_entities` row; add one only if a host needs Soup, sharing and trash.
- A new op kind also updates the README's op/result tables.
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

Skill: `pattern-database`.

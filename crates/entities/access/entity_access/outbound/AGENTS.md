# entity_access_outbound

Postgres adapter for `AccessRepository` and `ExplainAccessRepository`.
Family guide: [`entity_access`](../AGENTS.md).

## Start here

- `src/pg_access_repo.rs`: `PgAccessRepository`. Form Edit/Owner grants Edit
  on the backing database; form View grants database View only when that form
  shares its responses. Artifact grants derive backing-database access while the
  artifact is live: Edit/Owner as Edit, View/Comment as View. Link shares add
  no grant. Keep database, row, and Soup lookups in sync.
- `src/pg_access_repo/queries/`: one module per entity kind.
- `src/pg_explain_access_repo.rs`: `PgExplainAccessRepository` behind feature
  `explain_binary`, used by [`entity_access_cli`](../cli/AGENTS.md).

## Boundaries

  SQLx `TeamRole` and `AccessLevel` representations and their exhaustive domain
  conversions. Decode access levels to the public enum before ordering grants
  or returning repository results; only storage representations use SQLx.
  `agent_harness` (which query source ids directly), `properties_service`,
  and many crates' tests as a dev-dependency.

## Gotchas

- `queries/crm_history` reads flattened merge aliases by their current-record
  indexes under a statement timeout; it grants no access by itself.
- `get_documents_access` checks many documents in one statement
  (`queries/document_access/documents_access.sql`) and must answer each one as
  `get_document_access` does: change their sources together, and extend
  `test/documents_access.rs` and its fixture, which compare the two.
- A document link share (public or team) grants nothing when
  `document_id_is_guessable(id, owner)`; every link-share source keeps that.
- `EntityAudienceLookup::get_entity_audiences` resolves many entities' users at
  once: kinds whose users are exactly their `entity_access` grants go through
  one grouped lookup (`queries/entity_audiences.rs`: grants, then team and
  channel members once per distinct source). CRM audiences always read current
  membership; other kinds and single ids use the cached per-entity
  `get_users_by_entity`. Keep it in step with `get_entity_users`.
- `get_user_source_ids` is cached for 10 s per process and concurrent misses
  for one user share one query through `single_flight`. A failure then arrives
  as `Arc<sqlx::Error>`; `anyhow_access_error` classifies both forms, so route
  new callers' errors through it.

## Checks

- `just rust-test -p entity_access_outbound --all-features` (`SQLX_OFFLINE`
  unset; requires local MacroDB — `just setup_macrodb`). The fixtures live in
  `crates/entities/access/entity_access/fixtures`, which other crates' tests share.

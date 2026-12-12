# databases_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`databases`](../AGENTS.md).

## Map

- `entity_access_creators`: A creator's current grant on a database, asked of entity access on every call.
- `entity_access_directory`: Which databases a viewer can reach, asked of the owning `entity_access` domain, whose source-id and highest-gr…
- `pg_databases_repo`: Postgres repository for databases, tables, columns and row identities; cells are entity properties, written th…
- `pg_entity_property_hydrator`: Batched, viewer-access-gated live hydration of entity-property columns onto `DATABASE_ROW` pages.
- `pg_view_rows`: PostgreSQL reads in a view's global order, with keyset pagination and access-gated entity-property joins.
- `viewer_access`: Shared helper resolving a viewer's `entity_access` source ids (active channel memberships, team memberships, and user id) for hydrator and view-row queries.
- `pg_definition_store`: The `ColumnDefinitionStore` port over the properties domain: a column's definition is a `property_definition…
- `pg_starter`: Atomic starter database persistence.
- `pg_cell_store`: Cells as entity properties through the properties crate's adapter; a batch shares one transaction across the s…
- `gateway_event_publisher`: Table-changed and awareness fan-out through the connection gateway; each client re-runs its own queries as its…
- `wiring`: The one assembly of the databases service from its Postgres adapters, so every host runs the same SQL; hosts s…
- `backfill`: The one-off backfill of formula columns' stored cells.

## Scope

- Owns SQLx stores, liveness publishing, `wiring`, and `backfill` execution.
- `pg_databases_repo/test/journal/inverse_replay.rs` replays each change's
  inverse against Postgres through core's `apply_batch_for_test`
  (`databases_core/test-utils`, dev-only).
- Core includes no other adapter test suite. Keep SQL and fixture bytes intact
  when moving source or resources across manifests.

- `pg_databases_repo/sharing.rs` keeps its SQLx access-level codec private and
  maps reads back to the original domain enum before returning through ports.
  The existing core regression compiles that same canonical adapter source.

- Existing PostgreSQL test reads use the same adapter codec, then convert to
  domain permissions before their assertions. Keep SQL aliases and checks intact.

## Checks

- `cargo test -p databases_outbound --all-features` with `SQLX_OFFLINE` unset
  against a verified, dedicated MacroDB instance.

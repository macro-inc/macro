# entity_access_db_utils

Transactional helpers that own writes to the shared `entity_access` table: grant rows and
the channel-, team-, source-, folder- and direct-share helpers built on
`insert_entity_access_row`. Read-side checks → `crates/entities/access/entity_access`; which grants a new
entity gets → `crates/entities/access/entity_access_management`.

## Recipes

- Add a grant helper: `src/source_grants.rs` (or a new `src/<source>.rs`) → export from
  `src/lib.rs` → a fixture under `fixtures/*.sql` if the test needs seed rows.

## Checks

- `cargo test -p entity_access_db_utils` (`SQLX_OFFLINE` unset; `just db setup-macrodb`).

## Gotchas

- Helpers never commit; each takes the caller's `&mut Transaction<'_, Postgres>` (or
  `&mut PgConnection` when it needs no guard) and the caller commits once alongside its
  own row writes.
- Every helper that writes or revokes a grant calls `scoped_grants`, which refuses, under
  an agent session scope that may not share, a grant that adds access; a refusal is
  `sqlx::Error::InvalidArgument(SharingRefused::MESSAGE)` and the transaction writes
  nothing. A new grant writer or revoker calls it too.
- Not checked: deleting an entity's rows, membership cleanup (`source_grants`), inherited
  rows a folder move removes, and a new row's owner grant unless the owner is a team.
- `project_grants::inherit_project_grants` is not checked either: a move drops the old
  folder's rows before it inherits, so the write that files an entity calls
  `project_grants::refuse_filing` first, against the rows it holds then.
  `refuse_unregistered_filing` covers a document without a UUID, reading its folder
  chain's grants and owners. Databases and forms inherit in the same transaction as
  their `project_id` write.
- Folder direct-grant changes hold `team_share::acquire_guard` before entity/row locks,
  matching project topology propagation. Legacy non-UUID children inherit through their
  parent dynamically and get no UUID grant rows.
- `external_chat` entities use the generic direct-sharing facts and grant helpers;
  provider membership never creates a grant.

Rules: `.agents/rules/rust/db.md`.

# entity_registry_db_utils

Transactional writes to the `entity` table, run inside the caller's own
resource-row transaction. Reads are `crates/entities/registry/entity_registry/entity_registry`;
access-grant rows are `crates/entities/access/entity_access_db_utils`.

## Gotchas

- Helpers never commit the caller's transaction: register inside it, then
  commit once.
- `insert_entity` is idempotent (`ON CONFLICT (id) DO NOTHING`).
- `OwnedEntityRegistrar::register_owned_entity` registers the row and applies
  `OwnerGrantPolicy` grants atomically through a savepoint. It is not an
  ownership-transfer API: conflicting owners or types fail rather than
  re-granting to a different principal.
- Tree-wide trash, restore and purge use the `_many` variants and
  `delete_entities`, one statement per set of ids.

## Checks

- `cargo test -p entity_registry_db_utils` (`SQLX_OFFLINE` unset; local
  MacroDB from `just db setup-macrodb`).

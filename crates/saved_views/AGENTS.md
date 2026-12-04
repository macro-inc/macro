# saved_views

## What it is

Saved-view definitions, their icon and color appearance, revisions, effective
team sharing, and legacy personal REST storage. `SavedViewApi` is the one
contract both transports use: GraphQL for the app, and document storage's
`/saved_views/definitions` REST routes for the SDK.

## Start here

- `src/domain.rs`: authorization, membership validation, optimistic writes,
  bounded visible pagination, and the storage, membership and change-notifier
  ports.
- `src/pgsql.rs`: primary-backed SQLx queries, owner and revision guards, and
  per-ID transaction locks.
- `src/storage.rs`: legacy REST PATCH payload and excluded-default storage.
- `src/merge.rs`: `retarget_crm_list_companies_in` points CRM lists at the
  surviving company when companies merge, in the caller's transaction.

## Scope

- Owns: definitions, appearance, revisions, sharing and personal order.
- Not here: each consumer's versioned JSON configuration and query execution →
  the consumer; team membership evidence → the composition adapter.

## Boundaries

- Never query `team_user` from this crate; Teams-owned evidence comes through
  `MembershipPort` at composition.
- `MembershipPort::denied_view_kinds` supplies consumer access policy to both
  transports (the composition adapter gates `crm` and `crm-list` with the CRM
  member check). Denied definitions return not found and are left out of lists.
- Keep SQLx JSON wrappers in the PostgreSQL adapter, never the domain.

## Checks

- `cargo test -p saved_views` with a local migrated MacroDB and `SQLX_OFFLINE`
  unset.
- After changing SQL or migrations: `nix develop --command just prepare_db`.
- Migration checks use a fresh disposable database; run each concurrent-index
  migration separately with `PGOPTIONS="-c lock_timeout=2s"`.

## Gotchas

- Create, update, delete and reorder call `ChangeNotifier` once after commit
  (kind, acting user, teams shared before or after); retries, failed writes and
  legacy methods stay silent.
- Access checks fetch batches with `list_views_for_access_check`, validate
  viewer and owner against one primary-backed member list per team per batch,
  and recheck earlier views on later batches.
- Physical deletes leave permanent ID-only tombstones: never purge them or
  bypass the create lock. Deletion triggers must not take that lock after
  locking a row; creation rechecks tombstones after INSERT.
- Appearance (`model_entity::EntityAppearance`) lives outside consumer config,
  only owners write it, and metadata writes keep definition revisions and
  timestamps. Initial appearance is validated and inserted with the create.
- Order is personal: `saved_view_position` holds each viewer's position outside
  the definition. Lists sort placed views first, then creation time and ID (the
  cursor carries all three); `reorder` replaces one kind's order whole under a
  per-viewer, per-kind advisory lock.
- Owner departure disables sharing; the owner rejoining restores it.

## Related

- Skill: `database-core` · Rules: `.agents/rules/rust/architecture.md`

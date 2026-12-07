# saved_views

Saved-view definitions, appearance, revisions, team sharing and personal order.
`SavedViewApi` is the one contract both transports use: GraphQL for the app and
document storage's `/saved_views/definitions` REST routes for the SDK. Each
consumer owns its versioned JSON configuration and query execution. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p saved_views_core -p saved_views_outbound` with a local migrated MacroDB; after SQL or
  migration changes, `nix develop --command just rust prepare-db`.
- Migration checks use a fresh disposable database; run each concurrent-index
  migration separately with `PGOPTIONS="-c lock_timeout=2s"`.

## Gotchas

- Never query `team_user` here; membership comes through `MembershipPort` at
  composition. `MembershipPort::denied_view_kinds` supplies consumer access
  policy to both transports (`crm` and `crm-list` need the CRM member check);
  denied definitions return not found and are left out of lists.
- Create, update, delete and reorder call `ChangeNotifier` once after commit;
  retries, failed writes and legacy methods stay silent.
- Access checks batch with `list_views_for_access_check`, validate viewer and
  owner against one primary-backed member list per team per batch, and recheck
  earlier views on later batches.
- Physical deletes leave permanent ID-only tombstones: never purge them or
  bypass the create lock. Deletion triggers must not take that lock after
  locking a row; creation rechecks tombstones after INSERT.
- Appearance lives outside consumer config, only owners write it, and metadata
  writes keep definition revisions and timestamps.
- Order is personal (`saved_view_position`). Lists sort placed views first,
  then creation time and ID (the cursor carries all three); `reorder` replaces
  one kind's order whole under a per-viewer, per-kind advisory lock.
- Owner departure disables sharing; the owner rejoining restores it.
- `src/merge.rs` retargets CRM lists to the surviving company in the caller's
  transaction when companies merge.
- Keep SQLx JSON wrappers in the PostgreSQL adapter, never the domain.

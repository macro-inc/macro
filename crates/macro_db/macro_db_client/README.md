# Macro DB Client

This crate handles all database queries for Macro DB.

## Testing

**Prerequisite** Ensure you have your local macrodb running in docker before attempting to run tests.
Also, ensure you have populated your local macrodb with all necessary tables via prisma.

To ensure your local macrodb is up to date you can run the following:

```bash
just db setup-macrodb
```

To test, you must first run `just prepare_db` in the `macro_db_client` directory.
Then you can run `cargo test` to run the tests.

## Task catalog bindings

- `task_catalog_bindings` stores each task's primary catalog and original supplementary team once. `resolve_task_policy_scope(uuid)` reads that stored controller; it never follows later sharing, ownership, or membership changes. Retain controller IDs after account/team deletion.
- Creation calls `bind_task_catalog(text)` after initial grants and before Status admission. A deferred subtype trigger also captures older writers at commit. Legacy tasks receive one binding from current authoritative facts; their selections stay unchanged.
- The separate concurrent partial index precedes the no-transaction binding backfill. Its 1000-row pages commit independently and resume from durable progress; even an empty database gets `completed_at`. Activate stored-only readers afterward. The orchestrator bounds lock waits and elapsed work; a connection statement timeout covers the whole invocation, not each page. Drop a leftover invalid index before retrying its migration.
- `resolve_task_access_scope(uuid)` supplies read-only creation/backfill facts. Callers authorize access and lock writes; runtime policy readers use the immutable binding instead.

## Task dependency graph writes

`task_dependency_edges` is authoritative. The JSON-to-graph rollout bridge is
removed by `20261207172409_drop_task_dependency_json_trigger.sql`; graph-to-JSON
projection and dependency cleanup remain. Generic bulk-option services reject
Blocked by and Blocking with a typed 400 directing clients to dependency deltas.

Merge the removal only after #11844 is fully deployed to production and no old
service instances remain. Deploy the bulk-option rejection before applying the
removal migration; the normal migration-first order is not safe for those calls.
Never roll back to a JSON-only service after removing the bridge.

# Macro DB Client

This crate handles all database queries for Macro DB.

## Testing

**Prerequisite** Ensure you have your local macrodb running in docker before attempting to run tests.
Also, ensure you have populated your local macrodb with all necessary tables via prisma.

To ensure your local macrodb is up to date you can run the following:

```bash
just setup_macrodb
```

To test, you must first run `just prepare_db` in the `macro_db_client` directory.
Then you can run `cargo test` to run the tests.

## Task catalog bindings

- `task_catalog_bindings` stores each task's primary catalog and original supplementary team once. `resolve_task_policy_scope(uuid)` reads that stored controller; it never follows later sharing, ownership, or membership changes. Retain controller IDs after account/team deletion.
- Creation calls `bind_task_catalog(text)` after initial grants and before Status admission. A deferred subtype trigger also captures older writers at commit. Legacy tasks receive one binding from current authoritative facts; their selections stay unchanged.
- The separate concurrent partial index precedes the no-transaction binding backfill. Its 1000-row pages commit independently and resume from durable progress; even an empty database gets `completed_at`. Activate stored-only readers afterward. The orchestrator bounds lock waits and elapsed work; a connection statement timeout covers the whole invocation, not each page. Drop a leftover invalid index before retrying its migration.
- `resolve_task_access_scope(uuid)` supplies read-only creation/backfill facts. Callers authorize access and lock writes; runtime policy readers use the immutable binding instead.
- `property_options` has three optional fields any property can use: `option_group` (each property defines its values), an owner in `owner_user_id` or `owner_team_id` (never both; neither means the option belongs to its definition), and `source_option_id`, the option an owned copy was made from (only owned options have one, and an owner holds at most one copy of each source). Labels are unique per definition and owner, and option reads for a caller return only unowned options and those of the caller and their team. Owner columns, like bindings, carry no foreign keys; `property_options_owner_group_source` enforces these rules.
- Status uses them for catalogs: the group is the category (`backlog`, `unstarted`, `started`, `completed`, `canceled`, required on every Status option; `StatusCategory` in Status code), an owner is a personal or team catalog, and the unowned options are the system catalog's seven built-ins (`StatusOption::*_UUID`). A catalog's copy of a built-in points at it through `source_option_id`.

## Task dependency graph writes

`task_dependency_edges` is authoritative. The JSON-to-graph rollout bridge is
removed by `20261207172409_drop_task_dependency_json_trigger.sql`; graph-to-JSON
projection and dependency cleanup remain. Generic bulk-option services reject
Blocked by and Blocking with a typed 400 directing clients to dependency deltas.

Merge the removal only after #11844 is fully deployed to production and no old
service instances remain. Deploy the bulk-option rejection before applying the
removal migration; the normal migration-first order is not safe for those calls.
Never roll back to a JSON-only service after removing the bridge.

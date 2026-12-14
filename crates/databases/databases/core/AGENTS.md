# databases_core

The domain: models, ports and services. No I/O. Family guide: [`databases`](../AGENTS.md).

## Map

- `activity`: What counts as activity in the databases domain: every event maps through `Activity::attributed` with a `Commo…
- `catalog`: The viewer's catalog: every table they can see, with its columns bound to their definitions.
- `derivation`: Derived columns' stored cells.
- `entity_property_hydration`: Domain ports (`EntityPropertyRowHydrator`, `EntityPropertyCellHydrator`) for batched live projection of referenced-entity properties onto database rows and storage consumers.
- `events`: The durable `macro.databases` events other domains consume; open grids' liveness pings are the separate `Table…
- `journal`: The change journal: every committed batch, per table version it produced, with its ops, the inverse that undoe…
- `models`: Domain models: entities, commands, the batched row writes, and domain errors.
- `view_rows`: The ordered read model for a validated view of one authorized table.
- `storage`: Typed access to reusable storage for domains that own authorization and lifecycle.
- `entity_mutation`: The entity-mutation capabilities for databases: rename, move between folders, duplicate, trash, restore and pe…
- `ports`: Ports between the service and its adapters.
- `receipt`: The one way a database receipt is minted for a viewer: for the acting agent on the user's behalf, or for the u…
- `service`: The databases service: all authorization policy beyond receipt minting, and every use case's orchestration, ov…
- `sharing`: Sharing over `SharePermissionV2`: explicit channel grants and a team share with the owner's team, both through…
- `transfer`: Bounded, retry-safe table imports.
- also: `duplicate`, `starter`, `provisioning`

## Scope

`DatabaseRowWrites::apply_row_ops` takes an internal Edit receipt from a host that
authorizes through its own entity. It rejects the whole batch unless every op is
a row insert, update or delete.

- Owns models, typed operation planning, journal/undo policy, and access ports.
- Event contracts come from `macro_event_broker_core`.
- `cell_has_value` is the shared pure required-column predicate.
- Keep `apply_batch` private. The real-Postgres inverse-replay regression
  lives in the outbound journal tests and reaches it through the
  `#[doc(hidden)]` `apply_batch_for_test` behind `test-utils`
  (`src/service/test_access.rs`). The core has no Postgres or outbound
  dependency, not even a dev-dependency.

## Checks

- `just rust-test -p databases_core --all-features`

Activity models use `activity_core` with defaults disabled.

- `StorageRowProjection` supplies authorized host-computed values in bounded batches
  before filtering/ordering when the query uses them; otherwise project only the
  returned page. Retained-row queries narrow to their requested rows first.
  Recompute formulas fed by projected columns on every read path, only in memory.

# import_tracker

## What it is

Shared read-only issue tracker contracts and the transport over a connected app's API. Used by the reviewed workspace importer in `crates/integrations/import`.

## Start here

- `core/src/`: source-neutral typed inventory and ports.
- `outbound/src/`: fixed reads, pagination and rate-limit handling.

## Boundaries

The core owns source-neutral models and read ports without connectors.
The outbound layer keeps the connectors facade API re-exports and its
legacy normal provider/default request. The facade keeps the existing
domain and outbound paths and unconditional adapter activation.

Provider adapters read only. Planning, authorization, approval and writes to
Macro belong to `import`; credentials belong to `connectors`.

## Checks

- `cargo test -p import_tracker_core`
- `cargo test -p import_tracker_outbound`
- `cargo test -p import_linear -p import_jira`

## Gotchas

Never accept arbitrary GraphQL or request paths from callers. Inventory never
writes to the connected provider. Keep pagination complete and reject cursors
that repeat instead of silently truncating a workspace.

# import_linear

## What it is

Read-only Linear workspace inventory. Used by the reviewed workspace importer in `crates/integrations/import`.

## Start here

- `import_tracker::domain::model`: the typed inventory and read port this crate implements.
- `src/client.rs`, `src/client/`: fixed reads, pagination and rate-limit handling.

## Boundaries

Provider adapters read only. Planning, authorization, approval and writes to
Macro belong to `import`; credentials belong to `connectors`.

## Checks

- `cargo test -p import_linear`

## Gotchas

Never accept arbitrary GraphQL or request paths from callers. Inventory never
writes to the connected provider. Keep pagination complete and reject cursors
that repeat instead of silently truncating a workspace.

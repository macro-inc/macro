# import_fusion

## What it is

Read-only Autodesk Fusion inventory (hubs, projects, folders and each file's
latest version) and the download of one version's bytes, read through
Autodesk Platform Services on the user's `autodesk` connection. Used by the
reviewed workspace importer in `crates/import`.

## Checks

- `cargo test -p import_fusion`

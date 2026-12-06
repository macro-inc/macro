# password_import_wasm

Browser adapter for `password_import`: wasm-bindgen `detect` and `parse`,
returning the parsed export in the vault's import batch shapes. It runs in the
web import dialog's worker, so the export file never leaves the device.
Batching, duplicates and requests live in `apps/web/src/features/passwords`.

## Gotchas

- The serialized values are revealed secrets (the only crate enabling
  `password_import`'s `reveal-secrets`); nothing here logs or formats them.
- Folder keys are `folder:<index>` in parse order, stable for the same file,
  so a resumed import sends the same keys.
- The wire shapes mirror `crates/passwords` `ImportItem`/`ImportFolder`
  (`deny_unknown_fields`); change both together. `concealed` is not sent.
- Excluded from workspace-hack (`.config/hakari.toml`), like
  `password_import`.

## Checks

- `just --justfile apps/web/justfile build-password-import-wasm`.

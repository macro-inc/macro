# integration_catalog

The connector catalog's composition: builds the `integrations` services over
every source a process is configured for, keeps the catalog tables in
Postgres, and has the services' fake for other crates' tests.

## Scope

- Owns: `config` (`CatalogConfig::from_env` for the harness,
  `from_reader_env` for a process that only reads connections; every
  source's settings), `composition` (`compose`, the only constructor of the
  sources: each one `Registered` with its capabilities into one
  `SourceSet`; `Composed` holds the services, `catalog_admin`, `audit`,
  `vendor_routes()` and `start()`), `store` (`PgCatalogStore`, `PgCatalogWriter`; both take the
  registered source ids and leave out, logged once, the rows of a
  `sources.id` none declares: a source without credentials here),
  `fake` (`FakeConnectors`, feature `test-fakes`), `tooling/catalog_seed.py`
  (generates the catalog seed migration from the repo and Connect's registry
  at a pinned revision, plus the prod-enabled fixture the migrator test
  reads; `--apps`: the split's `integration_apps` names; never read the view `integrations`).
- Not here: the rules → `../integrations/core`; each source →
  `../sources/source_*`.

## Gotchas

- The only crate that may depend on a `source_*` crate (`.config/layers.toml`
  layers `integration_sources`, `integration_catalog`). Only
  `agent_harness_service` and `document_storage_service` depend on it
  (layer `integration_composition_roots`); everything else on
  `integrations_core` (`integrations_core::mcp_runtime` for the composed
  types), or on this crate as a dev-dependency for the fake. Its API owns
  its types (`config::CredentialsKey`, `CatalogConfig::without_sources`):
  never `pub use` an `integrations_outbound` or source item (CS-75).
- Call `compose` once per process: the caches live in its answer. A
  service mounts `vendor_routes()` beside its public callbacks and calls
  `start()` once.
- A source is on when its credentials are configured; which apps it serves
  is the catalog's (`/internal/connectors/catalog`), never a flag or env
  switch. A local stack sets the catalog up after boot (`xtask_local`
  `local/catalog.rs`).

- Regenerate the seed after `git -C ~/connect fetch origin` (Forgejo, never
  the `github` remote); bump `CONNECT_REV` only while the migration is
  unreleased. The generator fails on two serving integrations with one
  display name: fold the Connect provider (`FOLDS`) or list the name
  (`SAME_NAME`).

## Related

- Docs: `docs/runbooks/connector-catalog.md`

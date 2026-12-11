# source_nango

Nango Cloud as a source of connections. Catalog: the environment's
integration keys.

## Gotchas

- Its own `nango_connections` rows; API calls through Nango's proxy under
  each provider's base; MCP through agent sessions cached per process and
  dropped when a call fails (`Upstream::reporting_failures_to`).
- Rows keep the app id a connect was made for (`app_slug`, the connection's
  handle) and the integration key (the catalog's `source_app`). `holders`
  maps keys to slugs (`NangoAppCatalog::slugs_of`); a reconnect reuses the
  row of the same integration.
- Flows end in Nango's Connect UI: `finish` answers `Returned`, never a
  redirect. Registered with the `Holders` capability.
- Every alias in `models::PROVIDER_APPS` must be a shipped app id (tested).
- Only `integration_catalog` depends on this crate.

## Related

- Docs: `docs/runbooks/nango.md`

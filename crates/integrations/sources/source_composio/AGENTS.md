# source_composio

Composio as a source of connections. Catalog: the toolkits of the project's
enabled auth configs.

## Gotchas

- Its own `composio_connections` rows; the account a connect link made is
  kept in Redis (`links`) and only that one is completed.
- Rows keep the app id a connect was made for (`app_slug`, the connection's
  handle); the catalog's `source_app` is the toolkit. `holders` and a
  reconnect map toolkits to slugs (`ComposioAppCatalog::slugs_of`), so a
  row under Macro's id (`google_drive`) still counts for `googledrive`.
- Flows end on Composio's page: `finish` answers `Returned`, never a
  redirect. Registered with the `Holders` capability.
- Every alias in `models::TOOLKIT_APPS` must be a shipped app id (tested).
- Only `integration_catalog` depends on this crate.

## Related

- Docs: `docs/runbooks/composio.md`

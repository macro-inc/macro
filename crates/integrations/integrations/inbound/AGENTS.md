# integrations_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`integrations`](../AGENTS.md).

## Map

- `axum_router`: The authenticated `/connectors` routes, including `POST /connectors/callback` (a connect flow's redirect, posted by the web app; finished for the caller and the accounts they manage) and `/connectors/previous` (the apps held through a retired source, to connect again; `DELETE` forgets them).
- `catalog_admin`: `/internal/connectors/catalog` (read the tables, set a source, put rows, move an integration, name an app), internal callers only; operators' only way to change the catalog.
- `callbacks`: The public routes vendors and authorization servers redirect to: the OAuth callback for servers signed in to by URL (finished through the service with no caller), the client metadata document the host hands in, and the finished-connect page. The Connect vendor routes (pushed grant events, client JWKS) live in `source_macro_connect` and are mounted by the catalog.- `dto`: Shapes the HTTP API sends and receives, and the connector key's string form. Everything the web shows is computed by the server: a catalog app's `availability` (`available`/`unavailable`) and `notices` (`outage`, `unavailable`), a connector's `notices` (`outage`, `upgradeAvailable`, `mustReconnect`) and `iconUrl`; a core `Notice` of the other surface's kind is dropped, and none names a source. `source` (`macro`/`nango`/`pipedream`/`composio`/`custom`) is the serving source's declared `Provider.key`; a key the DTO doesn't know is a 500, never a guess.
- `managed`: The `/connectors` routes for an account the caller manages.
- `toolset`: The agent tools that discover connectors and add servers.

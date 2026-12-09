# connectors_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`connectors`](../AGENTS.md).

## Map

- `axum_router`: The authenticated `/connectors` routes, including `POST /connectors/callback` (the connector's consent redirect, posted by the web app) and `GET /connectors/replaced` (on `connect-v2`, the Pipedream apps a user must reconnect; the web's reconnect notice).
- `connector_events`: The connector service's pushed grant events (`POST /connectors/events`, RFC 8935 SETs).
- `callbacks`: The public routes vendors and authorization servers redirect to or post.
- `client_jwks`: `GET /connectors/jwks.json`, the public keys Macro signs with as the connector's client (its `jwks_uri`); 404 when none are configured.
- `dto`: Shapes the HTTP API sends and receives, and the connector key's string form.
- `managed`: The `/connectors` routes for an account the caller manages.
- `toolset`: The agent tools that discover connectors and add servers.

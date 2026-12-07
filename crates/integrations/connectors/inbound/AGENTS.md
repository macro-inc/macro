# connectors_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`connectors`](../AGENTS.md).

## Map

- `axum_router`: The authenticated `/connectors` routes.
- `callbacks`: The public routes vendors and authorization servers redirect to or post.
- `connector_events`: `POST /connectors/events`: the connector service's signed events.
- `dto`: Shapes the HTTP API sends and receives, and the connector key's string form.
- `managed`: The `/connectors` routes for an account the caller manages.
- `toolset`: The agent tools that discover connectors and add servers.

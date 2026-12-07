# calendar_events_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`calendar_events`](../AGENTS.md).

## Map

- `axum_router`: Axum routes for authenticated calendar queries.
- `dispatch_worker`: Queue worker driving calendar reminder dispatch.
- `join_request_router`: Axum routes for asking to join calendar events shared with a channel.
- `mutation_router`: Axum routes for authenticated calendar event mutations.
- `team_router`: Read-only team sharing and personal availability settings.
- `time_zone_router`: A person's own default time zone and device-zone prompt switch.
- `toolset`: AI toolset adapter exposing calendar CRUD to agents.
- `team_toolset`: AI adapter for coverage-aware team calendar availability.
- `replacement_router`: Confirmed replacement HTTP operations.

# message_translation_inbound

The inbound adapter: the authenticated, rate-limited `POST /translate/segments` route. Family guide: [`message_translation`](../AGENTS.md).

## Map

- `axum_router`: authenticates the acting user and applies the per-user hourly limit; the service decides entity access.

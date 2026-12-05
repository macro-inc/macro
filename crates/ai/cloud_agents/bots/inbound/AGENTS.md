# bots_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`bots`](../AGENTS.md).

## Map

- `axum_router`: Axum router for bot management.
- `channel_webhook_router`: Axum router for channel-scoped bot webhooks.
- `profile_consumer`: Kafka consumer pushing changed bot profiles to web clients.
- `toolset`: AI tools for managing bots.

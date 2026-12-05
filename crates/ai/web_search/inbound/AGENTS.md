# web_search_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`web_search`](../AGENTS.md).

## Map

- `axum_router`: HTTP adapter: `POST /web/search` and `POST /web/fetch` for any caller with a verified acting user (signed-in u…
- `toolset`: `WebSearch` and `WebFetch` agent tools, for every model and host.

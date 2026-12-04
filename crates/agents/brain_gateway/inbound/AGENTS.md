# brain_gateway_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`brain_gateway`](../AGENTS.md).

## Map

- `axum_router`: `/brain/openai/v1/responses` and `/brain/google/v1beta/models/{model}:{method}` on the harness's egress listen…

# macro_authorization_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`macro_authorization`](../AGENTS.md).

## Map

- `axum`: Axum extractors backed by the authorization service.

## Gotchas
- A manager credential's requests are recorded where the key resolves
  (`user_api_key.rs`): grant and manager agent id on the span, and the route
  template, method and status queued through `macro_tower_layers::ResponseHooks`
  to a batching writer. Never write it inline on the request path.

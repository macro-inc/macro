# macro_authorization_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`macro_authorization`](../AGENTS.md).

## Map

- `axum`: Axum extractors backed by the authorization service, and
  `require_internal`, the layer over a service's internal-only routes.

## Gotchas

- `axum/user_api_key.rs` holds a manager's credential to its grant's scopes,
  however the key resolved: `account_manager_scope::requirement` over the
  `OriginalUri` (nested routers strip their prefix), 403 with
  `x-macro-account-manager-scope` naming what the person could add. A route
  missing from that catalog is refused; anything `NotAccountManager` refuses
  outright is `NEVER` there (`ACCOUNT_MANAGER_NEVER_REFUSAL`). Routes serving
  several entity kinds also check the entity's scope in its extractor.
- A manager credential's requests are recorded where the key resolves
  (`user_api_key.rs`): grant and manager agent id on the span, and the route
  template, method and status queued through `macro_tower_layers::ResponseHooks`
  to a batching writer. Never write it inline on the request path.
- Layer `rewrite_program_json` inside compression (it reads handler JSON).

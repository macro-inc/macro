# account_manager_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`account_manager`](../AGENTS.md).

## Map

- `axum_router`: Axum router for account manager endpoints.

## Gotchas

- Legacy: grants claimed before delegation hold a `mak_` key (`key_hash`,
  only on an `active` row) that still authenticates as `via=legacy_key`;
  `approved` rows exist only from then and are activated by `POST
  /{id}/accept`. `POST /{id}/token` answers 410.

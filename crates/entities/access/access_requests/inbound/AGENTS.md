# access_requests_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`access_requests`](../AGENTS.md).

## Map

- `axum_router`: Authenticated HTTP adapters; policy lives in AccessRequestService.
- `dispatch`: Durable request event delivery; start one driver per service replica.

## Scope

- Owns HTTP identity extraction, response mapping, and durable delivery driver.
- Preserve retry-after responses and event delivery/cancellation ordering;
  workflow policy remains in the core service.

## Checks

- `just rust-test -p access_requests_inbound`

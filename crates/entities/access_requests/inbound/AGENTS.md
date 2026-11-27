# access_requests_inbound

## What it is

Part of `access_requests` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `access_requests_core`.
- Used by: the `access_requests` facade and composition roots.

## Scope

- Owns HTTP identity extraction, response mapping, and durable delivery driver.
- Preserve retry-after responses and event delivery/cancellation ordering;
  workflow policy remains in the core service.

## Checks

- `cargo check -p access_requests_inbound --all-features --tests`
- `cargo test -p access_requests_inbound`

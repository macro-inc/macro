# stripe_inbox_core

## What it is

Part of `stripe_inbox` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family; `stripe_provider` for the Stripe
  types it is generic over (`P: StripeTypes`). Tests use the SDK binding
  `stripe_sdk_types::StripeSdk` as a dev-dependency.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p stripe_inbox_core --all-features --tests`

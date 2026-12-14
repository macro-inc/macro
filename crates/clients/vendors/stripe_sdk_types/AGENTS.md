# stripe_sdk_types

## What it is

Billing: binds `stripe_provider::StripeTypes` to the `async-stripe` SDK's own
ids and subscription status (`StripeSdk`). Adapter composition pins its generic cores to
it, so callers keep exactly the SDK types.

## Start here

- `src/lib.rs`: `StripeSdk`.
- `src/test.rs`: the parse and serde contract cores rely on (prefixes, error
  text, any-string prices and products, the invoice null sentinel, the eight
  status spellings), read through the generic names.

## Boundaries

- Depends on: `async-stripe` (workspace features), `stripe_provider`.
- Used by: billing adapters, and core tests as a dev-dependency.

## Checks

- `just rust-test -p stripe_sdk_types`

## Gotchas

- A core must never take this as a normal dependency: it brings the SDK's
  HTTP runtime. Dev-dependencies are fine.

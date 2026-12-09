# stripe_provider

## What it is

Billing: the trait a domain core uses to name Stripe ids and subscription
status without depending on the Stripe SDK, which always pulls in an HTTP
runtime the core layer forbids.

## Start here

- `src/lib.rs`: `StripeTypes` (one associated type per id, plus the status
  and the status constants cores compare against) and `StripeId`.

## Scope

- Owns: the names and the bounds a core may rely on.
- Not here: the types themselves. `crates/clients/vendors/stripe_sdk_types` binds
  every name to the SDK's own type.

## Boundaries

- Depends on: serde.
- Used by: billing cores (`stripe_inbox_core`) generic over `P: StripeTypes`.

## Gotchas

- Never add a second implementation or a hand-written id type. Parsing,
  serde and errors must stay the SDK's; composition roots pin `P` to `StripeSdk`.
- Add a bound or status constant only when a core needs it; each is a
  contract every binding has to keep.

# teams_core

## What it is

Part of `teams` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p teams_core --all-features --tests`

The `ports` feature enables `domain_notice` and `team_service`; models and
repository/service traits remain available without defaults. Stripe-bearing
types take the pure `StripeTypes` provider parameter. Only dev dependencies
bind the exact SDK for existing pure tests through the private core-local
`src/sdk_domain.rs` and `src/sdk_service.rs` bindings. The production
bindings live in `teams_outbound::sdk`; no provider call belongs here.

With `ports`, `team_service::TeamServiceBuilderTypes` names the concrete
outputs of the four port-replacing builders through `WithContactsEnqueuer`,
`WithEventBroker`, `WithOpenSeatRelease`, and `WithOwnedEntityCleanup`.
Each output is the same `TeamServiceImpl` with one dependency replaced.
This adds a public type-level trait and generic associated types, also
reexported by `teams::domain::team_service`; existing concrete SDK service
aliases and builder behavior are preserved.

# teams_core

The domain: models, ports and services. No I/O. Family guide: [`teams`](../AGENTS.md).

## Map

- `contacts_enqueuer`: Outbound port for the contacts changes team membership causes.
- `crm_enqueuer`: Outbound port for triggering CRM-fanout backfills from the teams service.
- `crm_member_access`: Policy for per-member CRM access, independent of mailbox contribution.
- `customer_repo`: Contains the domain logic for teams handling the customers
- `domain_notice`: The one-time notice a team admin sends after creating a team for their work domain.
- `events`: Kafka event models for the `macro.teams` topic.
- `invite_rewards`: Rewards the person who brought a new member onto a team.
- `join_announcement`: One-time notices to colleagues who share a team's auto-join domain that a team now exists for their organizati…
- `model`: Contains the models for teams
- `open_seat_release`: Outbound billing port for seat departure and paid-plan changes.
- `owned_entity_cleanup`: Clearing everything a team owns before the team row is deleted.
- `subscription_terms`: A team subscription's terms: its period, interval and whether it is trialing, read by callers outside seat acc…
- `team_analytics`: Outbound port for product analytics emitted by the teams domain.
- `team_channels`: Outbound port for the channels that follow team membership.
- also: `team_crm_settings_repo`, `team_repo`, `team_service`, `sdk_domain`, `sdk_service`

## Checks

The core package exports `domain_notice` and `team_service`; models and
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
reexported by `teams_core::team_service`; existing concrete SDK service
aliases and builder behavior are preserved.

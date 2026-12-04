# teams

## What it is

Team membership, invites, roles, seats, team settings, and the `macro.teams`
lifecycle event producer that billing and CRM consume. The event contract
(schema, sanitization, delivery) is in [README.md](README.md).

## Start here

- `src/domain/team_service.rs`: creation, invites, membership, roles, settings.
- `src/domain/team_service/admission.rs`: `admit_member`, every join's path.
- `src/domain/team_service/invite_link.rs`, `invite_reminders.rs`: invite
  links and the hourly reminder sweep.
- `src/domain/owned_entity_cleanup.rs`: account and team deletion effects.
- `src/outbound/customer_repo/`: Stripe seats, personal plans and terms.
- `src/inbound/axum_router.rs`, `src/inbound/toolset.rs`: routes and AI tools.

## Scope

- Owns: the `"Team"` table, membership, invites, seats, the `macro.teams`
  Kafka producer.
- Not here: billing pricing → `crates/ai_billing`; CRM sync → `crates/crm`
  (this crate only enqueues); computers → `crates/hosted_runtimes`.

## Boundaries

- Depends on: `entity_access`, `contacts`, `channels`, `analytics_client`,
  `ai_toolset`.
- Used by: authentication_service, document_storage_service,
  calendar_service, agent_harness_service, `scheduled_action`, `ai_tools`,
  `ai_billing`, `calendar_scheduling`.
- `InviteRewarder` is a port billing implements: this crate never depends on
  `ai_billing`.

## Recipes

- Add a team mutation: `src/domain/team_service.rs` → `src/domain/events.rs`
  (if it publishes) → `src/outbound/team_repo.rs` → `src/inbound/axum_router.rs`.
- Repair missed teammate DMs: `just crates/teams/backfill_teammate_dms_local`
  (README, "Delivery semantics and compatibility").

## Checks

- `cargo test -p teams`

## Gotchas

- Team-admin mutations refuse programs and bots (`refuse_programs`, 403); an
  agent account's own key counts as a person.
- One team per user is enforced only by `team_owner_id_unique` and
  `team_user_user_id_unique`; a new insert path maps both to
  `CreateTeamError::AlreadyOnTeam` (409), not 500.
- Every join takes `lock_team_billing`, writes the membership and runs
  `admit_member`. The guard is not reentrant and its pool is small: keep
  Stripe calls out of it. A failed step undoes earlier ones after re-reading
  the team's billing.
- `end_personal_subscriptions` cannot be undone and never fails a join; the
  Stripe consumer calls `restore_member_seat_roles` after every personal revoke.
- A team is entirely free or entirely paid: when it starts paying,
  `bill_every_member_locked` sets an absolute seat count so retries are no-ops.
- Wrap each Stripe call in `traced(stripe_span!(...))`
  (`customer_repo/stripe_calls.rs`). Carry `stripe::PriceId` and validate
  configured ids before building `SeatPrices`.
- Premium has no annual price: annual subscriptions refuse Premium seats and
  joiners start on Business.
- Routes act on the caller's current team; a client holding a team passes
  `team_id` so `is_expected_team` answers 409 when it changed.
- Team deletion: `prepare_team_deletion` first, then
  `OwnedEntityCleanup::release_computers` before cancelling the subscription.
  `delete_team` lock or statement timeouts are `TeamError::Busy` (503) and a
  retry resumes. A new team-scoped CRM writer locks the team row first
  (`crates/crm/AGENTS.md`).
- CRM preference writes require `CrmAccessRollout`; the flag never affects
  reads or removal compensation.
- Invite emails fall back to the inviter's address if the display name lookup
  fails; never block an invite on it. Never trace user ids in role lookups.

## Related

- Docs: [README.md](README.md),
  [agent teammates](../../docs/design/agent-teammates.md)
- Rules: `.agents/rules/rust/db.md`

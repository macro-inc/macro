# teams

Team membership, invites, roles, seats, team settings and the `macro.teams`
lifecycle event producer that billing and CRM consume; the event contract and
delivery semantics are in [README.md](README.md). Pricing belongs to
`crates/billing/ai_billing` (through the `InviteRewarder` port: never depend on it),
CRM sync to `crates/databases/crm`, computers to `crates/ai/teammates/hosted_runtimes`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p teams_core -p teams_inbound -p teams_outbound`.
- Preview missed teammate DMs with
  `just crates/accounts/teams/backfill_teammate_dms_dev`. See the [README](README.md#delivery-semantics-and-compatibility) for repair commands.

## Gotchas

- Keep default link share, interface language, and blocked-task completion policy on `PatchTeamRequest`.

- Joining a team and team-admin mutations refuse programs and bots
  (`refuse_programs`, 403); an agent account's own key counts as a person.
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
- An agent account (`"User"."isAgent"`) joins on an included seat however it
  joins (`seat_included`, `SeatBilling::Included`): never a billed seat.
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
  ([crm](../../databases/crm/AGENTS.md)).
- CRM preference writes require `CrmAccessRollout`; the flag never affects
  reads or removal compensation.
- Invite emails fall back to the inviter's address if the display name lookup
  fails; never block an invite on it. Never trace user ids in role lookups.

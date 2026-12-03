# teams

## What it is

Part of account/workspace management — team membership, invites, roles,
CRM/analytics settings, and the `macro.teams` lifecycle event producer that
other features (billing, CRM) subscribe to. See `README.md` for the full
event contract (schema, sanitization, delivery semantics).

## Start here

- `core/src/team_service.rs`: the main service — creation, invites,
  membership, role changes, auto-join-domain toggle. Team-wide settings
  (default link share, interface language) are fields on `PatchTeamRequest`.
- `core/src/team_service/invite_link.rs`: the team's shareable invite link
  (`TeamInviteLinkService`) — who may see, create, reset, or turn it off, and
  joining through it via the same direct-join path as domain auto-join.
- `core/src/domain_notice.rs` + `join_announcement.rs`: the one-time email a
  new work-domain team sends to the creator's same-domain contacts who are not
  on Macro yet (`POST /team/domain-notice`, at most 25 per team). Its
  unsubscribe link is signed by the notification service at send time.
- `core/src/team_service/invite_reminders.rs` +
  `inbound/src/invite_reminder_worker.rs`: reminder emails for unanswered
  invites, swept hourly in `authentication_service`. The repository claims
  due invites and counts the reminder before sending, so replicas never
  double-send and a failed send drops that reminder rather than retrying.
- `core/src/invite_rewards.rs`: the `InviteRewarder` port, called when an
  invite is accepted or someone joins through an invite link (rewarding the
  sender or `team_invite_link.created_by`). Billing implements it in
  `authentication_service`.
- `outbound/src/billing_seats.rs` (feature `ai_billing`, roots only): serves
  billing's `TeamSeats` port from `TeamRepositoryImpl` and teams'
  `OpenSeatRelease` through the local `BillingOpenSeatRelease` wrapper over
  `ai_billing::BillingServiceImpl`. `ai_billing` must
  never depend on `teams`; domain code in `teams` must not use `ai_billing`.
- `core/src/owned_entity_cleanup.rs` + `open_seat_release.rs`: account/team
  deletion side effects (owned-entity transfer, seat release). Team deletion
  calls `OwnedEntityCleanup::release_computers` after the purge and before
  cancelling the subscription, so computers leave through their own lifecycle.
- `core/src/subscription_items.rs`: `TeamSubscriptionItems`, non-seat items
  (Macro computers) on the team subscription. Each computer bills ONE item at
  a price of its own (`create_computer_price` copies the catalog price; Stripe
  refuses two items of one price) carrying `computer_id` in item and price
  metadata, so items are matched by computer, never by price or count.
  `remove_team_subscription_item` treats an item or subscription already gone
  as `ItemRemoval::AlreadyGone`; `settle_subscription_item_change` ends an
  unknown outcome for good (`abandoned` receipts are never sent again). One Stripe update per
  change set, under the team billing lock, invoiced now with
  `error_if_incomplete` (a decline is `CustomerError::PaymentFailed`) and
  idempotent by key (`subscription_item_change` durable requests/receipts plus
  an atomic `macro_item_change` provider marker and Stripe's `Idempotency-Key`).
  Replay the receipt before resolving current subscription/prices. A change
  left pending is settled by the next holder of the subscription guard (applied
  iff its provider marker landed, else `abandoned`), so it never wedges seat,
  plan or computer changes. One younger than `PENDING_SETTLE_AFTER` (5 min)
  may still be in flight at Stripe (its sender let go of the guard, but its
  request may still be running), so instead of abandoning it the guard sends
  its exact stored request again under its own `Idempotency-Key`
  (`finish_in_flight_locked`): Stripe runs a key at most once, answers a
  finished request with its saved result and a running one with 409. Only a
  409 or other unknown answer refuses with `ItemChangeInFlight`. Callers
  keep one key per intent across retries (e.g. `computer-remove:{computer}:{effect}:{n}`; keys must be unique across every environment sharing the Stripe account, so they carry a computer or other global id, never only a per-database sequence number
  moves to `n+1` only once `n` definitely did not apply), so a retry replays
  its own change rather than being refused by it. A trialing subscription never
  gains a computer item (`SubscriptionTrialing`); its own replay sends the stored endpoint and exact
  request, including scheduled updates. Settling a key with no receipt writes
  an `abandoned` one on the team's subscription, fencing a send still on its
  way. Removing a computer's item archives its own price. Retain
  receipts after subscription/team deletion to prevent delayed duplicate charges.
  Seat prices passed here change seat items too.
  `team_payment_terms` (terms, the customer's credit balance, and the card:
  subscription default, else the customer's invoice default; `None` for a
  non-card method) and
  `preview_item_prorations` (one `invoices/upcoming/lines` with
  `always_invoice`; a price with no proration line is an error, never 0) serve
  the buy dialog only (`customer_repo/payment_terms.rs`).
  Catalog prices are cached per process (`customer_repo/stripe_calls.rs`;
  their amount, currency and interval never change); wrap each Stripe call in
  `traced(stripe_span!("stripe.<object>.<verb>", <object>_id = …), …)`.
- `inbound/src/axum_router.rs` / `inbound/src/toolset.rs`: HTTP routes and AI
  tool surface.
- `core/src/contacts_enqueuer.rs` (`ContactsEnqueuer`, adapter
  `outbound/src/contacts_enqueuer.rs`): the contacts side effects of membership,
  best-effort after the change commits. A join also enqueues legacy edges
  joiner ↔ teammates. Joins and removals send `directory_changed` both ways
  (the roster re-reads the member; the member re-reads the roster), and team
  deletion sends every member the whole roster. Teammates are computed from the
  roster, so nothing is written; a roster over 500 is sent as unknown.
  `authentication_service` wires it through the `contacts-list-writes` gate.
- `outbound/src/team_repo.rs`: the Postgres repository; reads use the supplied pool.
- `core/src/team_repo.rs`: reuse `get_user_teams` for viewer teams and `get_all_team_members` for team membership, including owners.

## Scope

- Owns: the `"Team"` table's lifecycle, membership, invites, and the
  `macro.teams` Kafka producer.
- Not here: billing/seat pricing logic → `crates/billing/ai_billing` (consumes this
  crate); CRM company/contact sync → `crates/databases/crm` (this crate only enqueues).

## Boundaries

- Depends on: `entity_access`, `contacts` (feature `outbound`), the team channel through its `TeamChannels` port (`core/src/team_channels.rs`, served by `authentication_service`; never depend on `channels`),
  `analytics_client`, `ai_toolset` (feature `ai_tools`).
- Used by: `services/authentication_service`, `services/document_storage_service`,
  `services/calendar_service`, `services/agent_harness_service`,
  `services/agent_harness_service`, `crates/agents/scheduled_action`, `crates/ai/agent_tools`,
  `crates/billing/ai_billing`, `crates/calendar/calendar_scheduling`.

## Recipes

- Add a team mutation: `core/src/team_service.rs` → `core/src/events.rs`
  (new event variant, if it should publish) → `outbound/src/team_repo.rs` →
  `inbound/src/axum_router.rs`.
- Repair missed teammate DMs: `just crates/accounts/teams/backfill_teammate_dms_local`
  (the binary is `tooling/teammate_dm_backfill`)
  (see README's "Delivery semantics" for when this is needed).

## Gotchas

- Inviting, creating an invite link, patching the team (roles, CRM access, default share scope), changing a member's plan, and the auto-join-domain and non-admin-invite toggles refuse an agent's program or a bot (`refuse_programs` in `inbound/axum_router.rs`, `macro_authorization::is_program_run`, 403). A person does those in Settings, Team; an agent account's own key counts as a person.
- Carry async-stripe's `stripe::PriceId` through generic item changes; validate
  once at configuration/provider boundaries.

- A user is on at most one team, enforced only by the `team_owner_id_unique`
  and `team_user_user_id_unique` constraints. `create_team` maps either
  violation to `CreateTeamError::AlreadyOnTeam` (409); a new insert path into
  `team` or `team_user` must map them too, or it answers 500.
- A trialing subscription that gains its first seat above Premium (Business or
  Max) ends the trial and starts a new billing cycle immediately. Every other
  seat change keeps the trial, including on a subscription already trialing
  on one, so its scheduled downgrades still apply at the trial's end.
- Seat prices come per plan and interval (`SeatPrices`, `PlanPrices`). A new
  seat item uses the price sold at the subscription's interval; an existing
  item keeps its price, so a legacy price is reused for added seats. Premium
  has no annual price: on an annual subscription Premium seats are refused
  (`PlanUnavailable`) and joining members start on Business
  (`SeatPlan::cheapest_at`, `joining_seat_plan`).
- A team is entirely free or entirely paid. An owner's checkout buys one
  seat per member (`billable_seat_count`; agent teammates' seats are
  included, so not counted), and when the subscription starts
  (`restore_permissions_for_team_members` with a `SubscriptionStart`) or the
  legacy backfill links the owner's subscription, `bill_every_member_locked`
  moves every member to the subscription's one plan and sets its seat count
  to the member count (`set_seat_count`, absolute, so a retry is a no-op).
  A subscription already split across plans is left alone.
- Every way of joining (invite, domain auto-join, invite link, agent
  teammate) takes the team billing guard (`lock_team_billing`), writes the
  membership row, and runs `admit_member` (`team_service/admission.rs`), so
  a join never races the team starting to pay. `admit_member` bills the seat
  on a paying team and adds the seat's roles, then releases the guard (its
  pool holds 4 connections per process: keep Stripe round trips out of it),
  joins the team channels, and last ends the joiner's personal plan
  (`end_personal_subscriptions`: nobody on a team pays for a plan of their
  own), which cannot be undone. A failed step undoes the ones before it
  under the guard. Once the guard was released the team may have started
  paying and billed everyone, so the undo reads the team's billing and the
  member's plan again, and removes every team role the member did not hold
  before joining. Never take the guard
  again while holding it (the legacy link is `link_owner_subscription_locked`):
  it is not reentrant.
- When a team starts paying (activation, or the legacy link), every member
  but the owner has their personal plan ended too, after the guard is
  released (`end_members_personal_plans`). Restore marks the team paying
  under the guard first, so the revoke of each ended plan re-stamps the
  member's seat roles. The legacy link bills the members before binding the
  team, so a failure part way leaves it unbound and the next join links again.
- `end_personal_subscriptions` (`customer_repo/personal_plans.rs`) cancels
  every live subscription without `team_id` metadata. An active one is
  cancelled with `prorate` and `invoice_now`, which credits the unused time
  to the customer's balance; that credit is refunded to the card (newest
  charges first) and debited from the balance, all under idempotency keys
  naming the subscription. Only the cancellation's own invoice counts (this
  subscription, stamped at the cancellation), finalized first if it is a
  draft. The balance is debited for whatever was refunded even when a later
  refund fails. A failed refund is logged and leaves the credit; it never
  fails the join. The personal plan's cancellation webhook then
  revokes its tier role, so the Stripe consumer calls
  `restore_member_seat_roles` after every personal revoke.
- A scheduled downgrade records its source and target plan
  (`subscription_plan_schedule.member_plans` values `{"from", "to"}`); a record
  written before Business is a bare target plan and reads as from Max.
- Creating or linking a team moves the owner's personal subscription onto the
  team, but the owner keeps the `professional_subscriber` role it granted. When
  the team subscription lapses, `revoke_permissions_for_team_members` removes
  that role too, unless the owner's Stripe customer still has an active or
  trialing subscription (another one, or the team's own when the lapse event
  is stale).
- Team routes resolve the caller's current team from the principal. A client
  holding a team (the SDK's `Team` handle) passes it as `team_id` to
  `POST /team/invite` and `GET /team/invites`, and `is_expected_team` answers
  409 in that same request when it is no longer the caller's team; without
  `team_id` the routes act on whatever team is current.

- Invite and reminder emails carry the inviter's display name
  (`TeamRepository::get_user_display_name`). A failed lookup is logged and the
  email falls back to the inviter's address, so it never blocks an invite.

- `team_invite.is_agent` makes an address with no account sign up as an agent.
  `authentication_service`'s agent setup joins the team, so the seat is added
  without a separate acceptance. Existing accounts accept like any other invite.
  Its email links to the agent signup page (`/app/signup/agent?team_invite=<id>`).

## Billing identifiers

- Use `stripe::PriceId` for seat price configuration, item quantity changes, and price lookups; its parse accepts any string, so callers validate configured ids before building `SeatPrices`.

## Checks

- `cargo test -p teams` (`SQLX_OFFLINE` unset).
- After query changes: `nix develop --command just prepare_db` from the repo root
  inside Nix.

- Registered external chats are human-owned; owned-entity cleanup treats their dependency order like other conversations.

## Related

- Docs: `crates/accounts/teams/README.md` · Rules: `.agents/rules/rust/db.md`

- Subscription item/pricing data errors are typed in `customer_repo/subscription_error.rs`, bridged to the existing customer error contract.

- `customer_repo/billing.rs` handles subscription locks, schedules, and request construction; `subscription_items.rs` handles item quantities and provider value mapping.

## Team vault cleanup

- Run `OwnedEntityCleanup::prepare_team_deletion` before census and ordinary cleanup;
  namespace failures stop before entity, session, subscription or team deletion.
  Retain its optional opaque guard in `ClearedTeam` through billing and row deletion.
  `delete_team` takes the team-share guard, then locks the team row (its `DELETE`) before the cascade reaches members, CRM pipelines and import receipts, all under a five-second `lock_timeout`, and the delete statement (with its cascade) under a 30-second `statement_timeout`, since a stream of import writes can keep it waiting one lock at a time: a timeout of either, or a deadlock, is `TeamError::Busy` (503), and deleting again resumes, since every step before it is idempotent. CRM import writes hold the team row `FOR KEY SHARE` (`crates/databases/crm/AGENTS.md`), so the delete waits for them instead of deadlocking. A new team-scoped CRM writer locks the team row before any row the cascade deletes, unless it holds the team-share guard, which serializes it with deletion already.
- Keep membership removal and rollback unchanged: vault items belong to the team,
  retain their creator, and lose departing members through current membership checks.

- `PATCH /team` accepts `member_crm_access` for a current admin/owner to change a plain member. Lock actor and target memberships before checking current roles; never deny admins/owners or combine this operation with role changes. `GET /team` returns effective `crm_member_access` separately from contribution consent. Removal compensation restores the stored CRM preference captured by `DELETE ... RETURNING`, including denials masked by an admin role.

- CRM preference writes require `CrmAccessRollout`; unwired services refuse them.
  The flag never affects read enforcement or removal compensation. Enable changes
  only after every old membership writer has drained.

## Split boundaries and features

- `teams_core` owns policy, models and port traits. Its Stripe identifiers are
  associated types of the pure `stripe_provider::StripeTypes` contract.
- `teams_outbound::sdk` binds the models and the team service to the
  `stripe_sdk_types::StripeSdk` identifier types; callers name those bindings
  there. Trait bounds and external implementations select that provider
  explicitly with `<teams::StripeSdk>`.
- The facade retains the original dependency feature requests, including the
  optional notification and Tokio requests under `ports`. Core features never
  forward SQLx or HTTP adapter features.
- With defaults disabled, models and repository/service port traits remain
  available. The port-dependent `domain_notice` and `team_service` modules
  require `ports`. This corrects the prior
  no-default module references to disabled notification/announcement imports;
  the prior broken profile has no compilation-equivalence claim.
- SQLx enum and link-share codecs are private to the outbound adapter; public
  enum identities, serialization and query text remain unchanged.
- Domain HTTP errors cross the local `TeamHttpError` boundary in the inbound
  adapter. Status, JSON and authorization behavior stay with their existing
  handlers; the handler return error type is intentionally local to HTTP.
- Repository deletion tests obtain `ClearedTeam` through the real `clear_team`
  flow and the existing registry reader. No unchecked production or test-utils
  constructor exposes a cleared-team proof.

Run package checks and tests separately for `teams`, `teams_core`,
`teams_inbound` and `teams_outbound`. The core's SDK binding is a dev dependency
for its existing pure tests. Database/provider tests require the selected
isolated local services; source preservation is not evidence they ran.

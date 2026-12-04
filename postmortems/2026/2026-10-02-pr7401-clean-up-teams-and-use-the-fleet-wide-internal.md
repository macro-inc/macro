---
pr: 7401
title: "fix(auth): clean up teams and use the fleet-wide internal key when deleting an account"
date: 2026-10-02
area: "auth"
crates:
  - "authentication_service"
  - "teams"
paths:
  - "crates/teams/README.md"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/main.rs"
  - "services/authentication_service/src/outbound/user_deletion.rs"
  - "services/authentication_service/src/service/user/delete_user.rs"
  - "services/authentication_service/src/service/user/delete_user/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): clean up teams and use the fleet-wide internal key when deleting an account

[#7401](https://github.com/macro-inc/macro/pull/7401), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Deleting an account did not clean up the team the user owned. Two things were wrong, and this PR fixes both.

**1. Account deletion has been failing at its first step in prod since #6838 shipped.**
The FusionAuth delete webhook runs `delete_user_data`, whose first step calls the scheduled-action service. That call was sent with the authentication service's *own* inbound internal key (the secret FusionAuth presents to us), but the scheduled-action and agent-harness services validate the fleet-wide internal key (the one we already use for the document-storage client). Every call came back `401 Unauthorized`, the fail-closed pipeline stopped, and nothing after it ran: no item deletion, no profile deletion, no account deletion, and therefore no team cleanup. Datadog shows `unable to complete user deletion … scheduled-actions: 401 Unauthorized` on every deletion in the last 30 days (~65 accounts).

The `UserDeletionAdapter` now takes the fleet-wide key (`config.service_internal_auth_key`). The in-process connection-gateway client in the same composition root had the same mistake and was failing `batch_send` with `InvalidCredentials`; it is switched to the same key.

**2. Even when the pipeline ran, the owner's team was only removed by the `team.owner_id → User` FK cascade.**
That skipped everything the teams domain does on `delete_team`: cancelling the Stripe team subscription, revoking the remaining members' team roles, publishing `team.deleted`, and clearing the team's GitHub installation rows. A plain member's deletion likewise cascaded away the `team_user` row without releasing the seat, leaving channels, or revoking roles.

The teams service gets a new internal use case, `TeamService::remove_user_from_all_teams`, which deletes any team the user owns exactly as `delete_team` does (with the deleted owner as the event actor) and leaves any team the user belongs to exactly as `remove_user_from_team` does (self-removal). `delete_team` / `remove_user_from_team` bodies were lifted into private helpers so the receipt-based handlers and the deletion path share one implementation. `delete_user_data` gains a `leave_teams` step, ordered after sessions and before items, so a teams failure is retried by FusionAuth like every other step.

**Review-round follow-ups (CodeRabbit / Bugbot):**
- The Stripe customer deletion in the webhook used to be fired before cleanup ran; deleting a customer cancels its subscriptions, which would race the team subscription cancellation now performed by `leave_teams`. It now runs only after `delete_user_data` succeeds.
- `cancel_subscription` in the Stripe adapter is idempotent: an already-cancelled or missing subscription counts as cancelled, so retries (and teams whose subscription already lapsed) no longer fail team deletion.
- A membership that disappears between the lookup and the removal (`UserNotInTeam`) is treated as already left, so retries cannot wedge on it.
- The local stack gave the authentication service a per-instan

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/7401)._

## How it was found

_not recorded_

## Prevention

- [ ] `cargo test -p teams` — new domain tests: owner path deletes the team and publishes `team.deleted` with the owner as actor; member path removes the membership and publishes `team.member_removed` with `removed_by == member_id`; no-team no-op; owned-team deletion failure surfaces and publishes nothing
- [ ] `cargo test -p authentication_service` — deletion ordering test now expects `actions → sessions → teams → items → profile → account`, and every failure point still halts the pipeline
- [ ] `cargo test -p xtask_local` — local env tests cover the shared-key wiring
- [ ] `just check`
- [ ] After deploy: delete a test account that owns a team on dev and confirm the webhook log shows no `scheduled-actions: 401`, the team row is gone, the Stripe subscription is cancelled, and remaining members lose the team subscriber role

## Prior art

_not recorded_

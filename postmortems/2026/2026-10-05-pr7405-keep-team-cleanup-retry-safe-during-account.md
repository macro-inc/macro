---
pr: 7405
title: "fix(auth): keep team cleanup retry-safe during account deletion (follow-up to #7401)"
date: 2026-10-05
area: "auth"
crates:
  - "authentication_service"
  - "teams"
paths:
  - "crates/teams/src/domain/customer_repo.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/outbound/customer_repo.rs"
  - "services/authentication_service/src/api/webhooks/user/delete_user_webhook.rs"
  - "services/authentication_service/src/main.rs"
  - "services/authentication_service/src/outbound/user_deletion.rs"
  - "services/authentication_service/src/service/user/delete_user.rs"
  - "services/authentication_service/src/service/user/delete_user/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): keep team cleanup retry-safe during account deletion (follow-up to #7401)

[#7405](https://github.com/macro-inc/macro/pull/7405), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #7401, which was merged while the review-round fixes were still landing on its branch. This PR carries exactly that commit (cherry-picked from the old branch) so the CodeRabbit and Bugbot findings on #7401 are actually in main.

- **Stripe customer deletion is a retryable pipeline step (Bugbot, high; CodeRabbit).** The delete webhook used to fire the Stripe customer deletion before cleanup ran. Deleting a customer cancels its subscriptions, which would race the team subscription cancellation that `leave_teams` now performs and make `delete_team_as` fail on retry. It is now a `UserDeletionGateway` step, `delete_billing_customer`, that runs after every profile is cleaned up and before the account row that remembers the customer id is deleted. A Stripe failure therefore keeps the account row, FusionAuth retries, and the step is idempotent (an already-deleted customer counts as deleted). The webhook no longer talks to Stripe directly.
- **`cancel_subscription` is idempotent.** An already-cancelled or missing subscription counts as cancelled, so retries after a partial failure (and teams whose subscription already lapsed) no longer fail team deletion.
- **A vanished membership counts as left (CodeRabbit).** `remove_user_from_all_teams` treats `UserNotInTeam` as success in the member branch, so a retry cannot wedge on it. Test added.
- **Local stack mirrors the deployed single-key topology (CodeRabbit).** The authentication service's `SERVICE_INTERNAL_AUTH_KEY` was a per-instance secret locally while every other service validated the shared `INTERNAL_API_KEY`, so the key fix in #7401 would 401 locally. Deployed environments point both at one secret; `xtask_local` now does too (rather than branching on local mode in the service). Tests added.

## How it was found

_not recorded_

## Prevention

- [x] `cargo test -p teams` — 5 `remove_user_from_all_teams_*` domain tests pass (219 total; a handful of DB-backed repo tests flaked once in the sqlx harness and passed on re-run)
- [x] `cargo test -p authentication_service` — deletion ordering test now expects `… → profile → customer → account`, every failure point still halts
- [x] `cargo test -p xtask_local` — 123 pass, including the new shared-key assertions
- [x] `just check`
- [ ] After deploy: delete a dev account that owns a paying team and confirm the subscription is cancelled once, the team row is gone, and no `unable to complete user deletion` log appears

## Prior art

_not recorded_

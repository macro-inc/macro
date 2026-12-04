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
source: enriched
---

# fix(auth): keep team cleanup retry-safe during account deletion (follow-up to #7401)

[#7405](https://github.com/macro-inc/macro/pull/7405), merged 2026-10-05.

## Symptom

Account deletion could fail during team cleanup on a retry.

## Root cause

The delete webhook could remove the billing customer before team subscription cancellation, and the cleanup paths could treat an already removed subscription or membership as an error.

## Fix

User deletion runs customer deletion as a retryable gateway step after profile cleanup and before deleting the account row. `customer_repo.rs` and `team_service.rs` treat an already canceled subscription or vanished membership as completed cleanup.

## How it was found

_not recorded_

## Prevention

`remove_user_from_all_teams_treats_a_vanished_membership_as_left` in `teams/src/domain/team_service/test.rs` checks membership cleanup on retry.

## Prior art

- [#7401](https://github.com/macro-inc/macro/pull/7401): Added team cleanup during account deletion.

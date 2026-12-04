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
source: enriched
---

# fix(auth): clean up teams and use the fleet-wide internal key when deleting an account

[#7401](https://github.com/macro-inc/macro/pull/7401), merged 2026-10-02.

## Symptom

Account deletion stopped before cleanup with a scheduled-actions HTTP 401. Deleting an owner also needed to run normal team removal logic.

## Root cause

Authentication used its inbound key for a service client expecting the fleet-wide internal key. Team removal relied on the owner foreign-key cascade instead of the team service.

## Fix

The deletion adapter and gateway client use the fleet-wide client credential. The deletion pipeline calls `TeamService::remove_user_from_all_teams` before removing the account so team deletion and member departure use their domain operations.

## How it was found

Production logs showed scheduled-action authorization failures during account deletion.

## Prevention

`teams/src/domain/team_service/test.rs` adds account team cleanup coverage.

## Prior art

- [#6838](https://github.com/macro-inc/macro/pull/6838): Introduced the deletion path that used the mismatched credential.

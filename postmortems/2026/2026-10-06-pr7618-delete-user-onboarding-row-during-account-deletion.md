---
pr: 7618
title: "fix(auth): delete user_onboarding row during account deletion"
date: 2026-10-06
area: "auth"
crates:
  - "authentication_service"
  - "onboarding"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-64aa3a93393e7f41ac67116ad6913b4d46f0b406f538e85152d0aac7f107e95c.json"
  - "Cargo.lock"
  - "crates/onboarding/Cargo.toml"
  - "crates/onboarding/src/domain/ports.rs"
  - "crates/onboarding/src/domain/service/test.rs"
  - "crates/onboarding/src/outbound/pg_onboarding_repo.rs"
  - "crates/onboarding/src/outbound/pg_onboarding_repo/test.rs"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/main.rs"
  - "services/authentication_service/src/outbound/user_deletion.rs"
  - "services/authentication_service/src/service/user/delete_user.rs"
  - "services/authentication_service/src/service/user/delete_user/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): delete user_onboarding row during account deletion

[#7618](https://github.com/macro-inc/macro/pull/7618), merged 2026-10-06.

## Symptom

Account deletion left a user onboarding row after removing the profile.

## Root cause

`user_onboarding` had no foreign key to the profile table, and `delete_user.rs` did not explicitly delete the row.

## Fix

The authentication service wires `PgOnboardingRepo` into its deletion adapter and calls `delete_onboarding` before removing the profile. The repository delete tolerates an already absent row.

## How it was found

_not recorded_

## Prevention

`crates/onboarding/src/outbound/pg_onboarding_repo/test.rs` checks deleting an existing row and repeated deletion of an absent row.

## Prior art

- [#7405](https://github.com/macro-inc/macro/pull/7405): Earlier work keeping account deletion cleanup safe to retry.

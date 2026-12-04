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
source: backfilled
---

# fix(auth): delete user_onboarding row during account deletion

[#7618](https://github.com/macro-inc/macro/pull/7618), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The user_onboarding table is keyed by the profile id (`macro|<email>`) with no foreign key to "User", so the FusionAuth delete-user webhook left the row behind after the profile was removed.

- Add `OnboardingRepo::delete_row` (idempotent) with the Postgres implementation and DB-backed tests in the owning `onboarding` crate.
- Add a `delete_onboarding` step to `UserDeletionGateway`, run before `delete_profile` so a failure is retried instead of orphaning the row.
- Wire `PgOnboardingRepo` into `UserDeletionAdapter` from the authentication service composition root.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

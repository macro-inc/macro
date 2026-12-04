---
pr: 10393
title: "fix(teams): return 409 when creating a team while already on one"
date: 2026-11-12
area: "teams"
crates:
  - "sdk"
  - "teams"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/inbound/axum_router.rs"
  - "crates/teams/src/inbound/axum_router/create_team.rs"
  - "crates/teams/src/outbound/team_repo.rs"
  - "crates/teams/src/outbound/team_repo/test.rs"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
severity: user-facing
source: backfilled
---

# fix(teams): return 409 when creating a team while already on one

[#10393](https://github.com/macro-inc/macro/pull/10393), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A user can be on at most one team, and only the `team_owner_id_unique` and `team_user_user_id_unique` constraints enforce it. `POST /team` from a user who is already a member hit the membership constraint, rolled the transaction back, and answered 500 "unable to create team". The client had no way to tell the user why. This showed up in dev QA when a QA account that already belonged to a team tried to create one.

## Fix

- `CreateTeamError::AlreadyOnTeam`, mapped from either constraint violation in the team repository's `From<sqlx::Error>`.
- `POST /team` answers 409 with "you are already on a team; leave it before creating a new one", and the utoipa responses list the 409.
- The auth OpenAPI specs (web and SDK copies) and `packages/sdk/generated/auth/types.gen.ts` gain the 409. The specs were edited to match utoipa's output, because the local devshell was unavailable. CI's freshness check regenerates them.
- A DB-backed repository test: an existing member and an existing owner of a fixture team each get `AlreadyOnTeam`, and no team row is left. It uses runtime `sqlx::query_scalar`, so no `.sqlx` cache changes.
- A `crates/teams/AGENTS.md` gotcha for future insert paths.

Tests ran only in CI. Locally I ran only rustfmt on the touched files and read through the diff, because the machine was overloaded.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

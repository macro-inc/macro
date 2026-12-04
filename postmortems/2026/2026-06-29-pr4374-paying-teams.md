---
pr: 4374
title: "fix(team): paying teams"
date: 2026-06-29
area: "team"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-b3908e74b7e17fe7a0910abf70f933a832d32ef6df78eb3e327b4fe282dd67ed.json"
  - "rust/cloud-storage/teams/src/domain/team_repo.rs"
  - "rust/cloud-storage/teams/src/domain/team_service.rs"
  - "rust/cloud-storage/teams/src/domain/team_service/test.rs"
  - "rust/cloud-storage/teams/src/inbound/axum_router/create_team.rs"
  - "rust/cloud-storage/teams/src/inbound/axum_router/premium_user.rs"
  - "rust/cloud-storage/teams/src/outbound/team_repo.rs"
  - "rust/cloud-storage/teams/src/outbound/team_repo/test.rs"
severity: user-facing
source: backfilled
---

# fix(team): paying teams

[#4374](https://github.com/macro-inc/macro/pull/4374), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- attach teams subscription id and set to paying immediately on creation
- add in backfill to correctly fix any current teams broken from this bug
- add tests to ensure backfill works as expected

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

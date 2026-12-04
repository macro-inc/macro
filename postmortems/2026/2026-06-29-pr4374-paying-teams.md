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
source: enriched
---

# fix(team): paying teams

[#4374](https://github.com/macro-inc/macro/pull/4374), merged 2026-06-29.

## Symptom

A newly created team could be treated as unpaid despite its owner's active subscription.

## Root cause

Team creation used the premium check as a boolean and discarded the subscription ID,
leaving the team without billing state.

## Fix

`rust/cloud-storage/teams/src/inbound/axum_router/premium_user.rs` carries the
subscription ID through `create_team.rs` into the team insert, which sets the paid state
immediately. `teams/src/domain/team_service.rs` adds a subscription backfill for legacy
teams.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/teams/src/domain/team_service/test.rs` covers the legacy backfill.
`teams/src/outbound/team_repo/test.rs` updates repository tests for subscription-aware
creation.

## Prior art

- [#4045](https://github.com/macro-inc/macro/pull/4045): Requires an active subscription before team creation.
- [#2164](https://github.com/macro-inc/macro/pull/2164): Also enforces the premium requirement on team creation.

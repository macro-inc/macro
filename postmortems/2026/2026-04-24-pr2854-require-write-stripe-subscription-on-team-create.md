---
pr: 2854
title: "fix(team): require write stripe subscription on team create"
date: 2026-04-24
area: "team"
crates: []
paths:
  - "rust/cloud-storage/teams/src/inbound/axum_router/middleware.rs"
severity: user-facing
source: enriched
---

# fix(team): require write stripe subscription on team create

[#2854](https://github.com/macro-inc/macro/pull/2854), merged 2026-04-24.

## Symptom

A user with the professional-features permission could create a team without subscription write permission.

## Root cause

The extractor in `teams/src/inbound/axum_router/middleware.rs` only checked `ReadProfessionalFeatures` in the create-team flow.

## Fix

Require both `ReadProfessionalFeatures` and `WriteStripeSubscription` through `CREATE_TEAM_PERMISSION`. Return `MissingPermission` if either one is absent.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2164](https://github.com/macro-inc/macro/pull/2164): introduced the premium permission check on team creation.

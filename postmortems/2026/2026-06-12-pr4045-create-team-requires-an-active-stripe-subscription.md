---
pr: 4045
title: "fix(team): create team requires an active stripe subscription"
date: 2026-06-12
area: "team"
crates: []
paths:
  - "js/app/packages/service-clients/service-auth/generated/client.ts"
  - "js/app/packages/service-clients/service-auth/openapi.json"
  - "rust/cloud-storage/teams/src/domain/team_repo.rs"
  - "rust/cloud-storage/teams/src/domain/team_service.rs"
  - "rust/cloud-storage/teams/src/domain/team_service/test.rs"
  - "rust/cloud-storage/teams/src/inbound/axum_router/create_team.rs"
  - "rust/cloud-storage/teams/src/inbound/axum_router/mod.rs"
  - "rust/cloud-storage/teams/src/inbound/axum_router/premium_user.rs"
severity: user-facing
source: enriched
---

# fix(team): create team requires an active stripe subscription

[#4045](https://github.com/macro-inc/macro/pull/4045), merged 2026-06-12.

## Symptom

An authenticated user could reach team creation without an active Stripe subscription.

## Root cause

`create_team.rs` accepted `MacroUserExtractor` and did not require the premium subscription check.

## Fix

`create_team.rs` requires `PremiumUserExtractor`, which checks `TeamService::is_user_premium`. The service checks for a Stripe customer and active subscription, and the extractor returns 403 when the user is ineligible.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/teams/src/domain/team_service/test.rs` covers the premium check, including a customer without an active subscription.

## Prior art

- [#2164](https://github.com/macro-inc/macro/pull/2164): Earlier fix restricting team creation to premium users.

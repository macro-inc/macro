---
pr: 437
title: "fix: remove hard coded test stripe price id"
date: 2025-12-03
area: "repo"
crates: []
paths:
  - "infra/stacks/authentication-service/Pulumi.dev.yaml"
  - "infra/stacks/authentication-service/Pulumi.prod.yaml"
  - "infra/stacks/authentication-service/index.ts"
  - "rust/cloud-storage/authentication_service/src/config.rs"
  - "rust/cloud-storage/authentication_service/src/main.rs"
  - "rust/cloud-storage/teams/src/domain/model.rs"
  - "rust/cloud-storage/teams/src/domain/team_service.rs"
  - "rust/cloud-storage/teams/src/outbound/customer_repo.rs"
severity: user-facing
source: enriched
---

# fix: remove hard coded test stripe price id

[#437](https://github.com/macro-inc/macro/pull/437), merged 2025-12-03.

## Symptom

Team subscription creation used a test Stripe price ID across environments.

## Root cause

The team customer repository hard-coded the price in `rust/cloud-storage/teams/src/outbound/customer_repo.rs` when constructing the subscription.

## Fix

Add `STRIPE_PRICE_ID` to the authentication service configuration and wire the environment-specific secret through `infra/stacks/authentication-service/index.ts`. In `rust/cloud-storage/authentication_service/src/main.rs`, resolve the secret outside local development and pass the resulting price ID to `CustomerRepositoryImpl`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

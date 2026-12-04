---
pr: 2254
title: "fix(analytics): stripe subscription events not tracked in posthog"
date: 2026-03-30
area: "analytics"
crates: []
paths:
  - "infra/stacks/authentication-service/Pulumi.dev.yaml"
  - "infra/stacks/authentication-service/Pulumi.prod.yaml"
  - "infra/stacks/authentication-service/index.ts"
  - "rust/cloud-storage/analytics_client/src/lib.rs"
  - "rust/cloud-storage/analytics_client/src/providers/mod.rs"
  - "rust/cloud-storage/analytics_client/src/providers/posthog.rs"
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
  - "rust/cloud-storage/authentication_service/src/config.rs"
  - "rust/cloud-storage/authentication_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(analytics): stripe subscription events not tracked in posthog

[#2254](https://github.com/macro-inc/macro/pull/2254), merged 2026-03-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds posthog as a provider to the analytics client on the backend and updates the stripe subscription tracking to send the events to posthog as well.

Note: If we want to use posthog for feature flags on the backend in the future, we'll want to make a standalone posthog client probably.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

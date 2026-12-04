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
source: enriched
---

# fix(analytics): stripe subscription events not tracked in posthog

[#2254](https://github.com/macro-inc/macro/pull/2254), merged 2026-03-30.

## Symptom

Stripe subscription events were missing from PostHog analytics.

## Root cause

The backend analytics client had no PostHog provider in the subscription-tracking path.

## Fix

`analytics_client/src/providers/posthog.rs` implements the provider and the authentication service sends Stripe subscription events through it. The authentication infrastructure passes in the provider configuration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

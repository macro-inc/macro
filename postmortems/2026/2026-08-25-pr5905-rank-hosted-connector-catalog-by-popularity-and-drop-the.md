---
pr: 5905
title: "fix: Rank the hosted connector catalog by popularity and drop the curated pin list"
date: 2026-08-25
area: "repo"
crates:
  - "sdk"
  - "src"
  - "web"
paths:
  - "apps/web/src/features/setup/flow/ConnectorCatalogStep.tsx"
  - "apps/web/src/features/setup/flow/OnboardingFlow.tsx"
  - "apps/web/src/features/setup/flow/onboardingConnectorConfig.test.ts"
  - "apps/web/src/features/setup/flow/onboardingConnectorConfig.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "packages/sdk/generated/cognition/sdk.gen.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
severity: user-facing
source: "written"
---

# fix: Rank the hosted connector catalog by popularity and drop the curated pin list

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#5905](https://github.com/macro-inc/macro/pull/5905), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

The settings integration catalog used a separate featured-server list.

## Fix

The retired connector adapter drops the featured-server list and uses the popularity-ranked catalog. `ConnectorCatalogStep.tsx` exposes the searchable catalog during onboarding when the connector stack supports it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

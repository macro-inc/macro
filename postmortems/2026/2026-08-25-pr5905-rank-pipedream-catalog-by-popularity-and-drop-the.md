---
pr: 5905
title: "fix: Rank Pipedream catalog by popularity and drop the curated pin list"
date: 2026-08-25
area: "repo"
crates:
  - "pipedream_mcp"
  - "sdk"
  - "src"
  - "web"
paths:
  - "apps/web/src/features/settings/PipedreamIntegrations.tsx"
  - "apps/web/src/features/setup/flow/ConnectorCatalogStep.tsx"
  - "apps/web/src/features/setup/flow/OnboardingFlow.tsx"
  - "apps/web/src/features/setup/flow/onboardingConnectorConfig.test.ts"
  - "apps/web/src/features/setup/flow/onboardingConnectorConfig.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/core/pipedream/ConnectorIcon.tsx"
  - "apps/web/src/lib/core/pipedream/catalog.ts"
  - "apps/web/src/lib/core/pipedream/flag.ts"
  - "apps/web/src/lib/queries/pipedream-connectors.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/pipedreamCatalogEntryResponse.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/pipedreamCatalogResponse.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/pipedream_mcp/src/domain/models.rs"
  - "crates/pipedream_mcp/src/domain/ports.rs"
  - "crates/pipedream_mcp/src/domain/service/catalog.rs"
  - "crates/pipedream_mcp/src/domain/service/catalog/test.rs"
  - "crates/pipedream_mcp/src/inbound/axum_router.rs"
  - "crates/pipedream_mcp/src/outbound/api.rs"
  - "packages/sdk/generated/cognition/sdk.gen.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
severity: user-facing
source: enriched
---

# fix: Rank Pipedream catalog by popularity and drop the curated pin list

[#5905](https://github.com/macro-inc/macro/pull/5905), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

The settings integration catalog used a separate featured-server list.

## Fix

`PipedreamIntegrations.tsx` drops the featured-server list and uses the popularity-ranked catalog. `ConnectorCatalogStep.tsx` exposes the searchable catalog during onboarding when the connector stack supports it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

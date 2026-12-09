---
pr: 222
title: "fix(connectors): list Macro's own apps when the connector's catalog can't be read"
date: 2026-12-09
area: "connectors"
crates:
  - "connectors"
  - "web"
  - "sdk"
paths:
  - "apps/web/src/features/settings/connections/catalog-rows.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.test.tsx"
  - "apps/web/src/lib/queries/connectors/catalog.ts"
  - "apps/web/src/lib/queries/connectors/wire.test.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/catalogPage.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/integrations/connectors/core/src/discovery.rs"
  - "crates/integrations/connectors/core/src/service.rs"
  - "crates/integrations/connectors/inbound/src/axum_router.rs"
  - "crates/integrations/connectors/inbound/src/axum_router/test.rs"
  - "crates/integrations/connectors/inbound/src/dto.rs"
  - "crates/integrations/connectors/inbound/src/test_support.rs"
  - "crates/integrations/connectors/outbound/src/app_directory.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/connector.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/connector/test.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/merged.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/merged/test.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/native.rs"
  - "crates/integrations/connectors/outbound/src/connector/source/test.rs"
  - "crates/integrations/connectors/outbound/src/fake/discovery_test.rs"
  - "crates/integrations/connectors/outbound/src/fake/service_test.rs"
  - "crates/integrations/connectors/outbound/src/fake/service_test/connect_v2.rs"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "postmortems/2026/2026-12-09-pr222-list-macros-own-apps-when-the-connectors-catalog-cant-be-read.md"
severity: user-facing
source: written
---

# fix(connectors): list Macro's own apps when the connector's catalog can't be read

[#222](https://github.com/macro-inc/macro-internal/pull/222).

## Symptom

With connect-v2 on, Integrations showed only "Couldn't load the app catalog" when Macro's client login to the connector service was refused, so even GitHub and servers added by URL could not be reached from the catalog.

## Root cause

`ConnectorAppDirectory::apps` returned the connector's `/providers` error with `?`, so one unreadable upstream failed the whole catalog page (500). The listing (`SourceOutage::Fail`) likewise failed when it could not read the connector's catalog for held connections.

## Fix

The ConnectV2 directory answers GitHub alone with `incomplete: true` when the connector's catalog can't be read, logging the reason and recording it on `connectors.connector_catalog`. The listing uses a new `SourceOutage::Listing` that leaves out the connector's connections instead of failing. The web lists what it got and says some apps can't be listed right now.

## How it was found

A local stack against the hosted connector with an unregistered client signing key id.

## Prevention

Wiremock tests for a refused client login (401 invalid_client), a failing `/providers` (503) and an unreachable connector; fake-service tests for the listing.

## Prior art

The flag-off merged directory already falls back to the native catalog when the hosted directory is down (`app_directory/merged.rs`); this applies the same rule to the ConnectV2 directory. No earlier postmortem covers the connector catalog.

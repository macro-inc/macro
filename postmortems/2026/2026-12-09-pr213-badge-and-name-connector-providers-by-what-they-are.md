---
pr: 213
title: "fix(integrations): badge and name connector providers by what they are"
date: 2026-12-09
area: "integrations"
crates:
  - "connectors_core"
  - "connectors_inbound"
  - "connectors_outbound"
  - "agent_harness_service"
  - "web"
  - "sdk"
paths:
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/connections/badges.test.tsx"
  - "apps/web/src/features/settings/connections/catalog-rows.tsx"
  - "apps/web/src/features/settings/connections/import-action.test.tsx"
  - "apps/web/src/features/settings/connections/import-action.tsx"
  - "apps/web/src/features/settings/connections/integration-items.tsx"
  - "apps/web/src/features/settings/connections/integrations-list.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.test.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "apps/web/src/features/settings/connections/leftover-row.tsx"
  - "apps/web/src/features/settings/connections/model.test.ts"
  - "apps/web/src/features/settings/connections/model.ts"
  - "apps/web/src/lib/core/connectors/ConnectedAppIcon.tsx"
  - "apps/web/src/lib/core/connectors/app-icons.ts"
  - "apps/web/src/lib/queries/connectors/catalog.ts"
  - "apps/web/src/lib/queries/connectors/index.ts"
  - "apps/web/src/lib/queries/connectors/keys.ts"
  - "apps/web/src/lib/queries/connectors/wire.test.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/catalogApp.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/catalogAppSurfaces.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/catalogSurfaces.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/integrations/connectors/core/src/discovery.rs"
  - "crates/integrations/connectors/inbound/src/dto.rs"
  - "crates/integrations/connectors/inbound/src/dto/test.rs"
  - "crates/integrations/connectors/inbound/src/test_support.rs"
  - "crates/integrations/connectors/outbound/src/app_directory.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/connector.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/connector/test.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/merged/test.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/native.rs"
  - "crates/integrations/connectors/outbound/src/connector/source.rs"
  - "crates/integrations/connectors/outbound/src/connector/source/test.rs"
  - "crates/integrations/connectors/outbound/src/fake/discovery_test.rs"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/cognition/index.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "services/agent_harness_service/src/cognition/api/swagger.rs"
  - "postmortems/2026/2026-12-09-pr213-badge-and-name-connector-providers-by-what-they-are.md"
severity: user-facing
source: written
---

# fix(integrations): badge and name connector providers by what they are

[#213](https://github.com/macro-inc/macro-internal/pull/213).

## Symptom

With the `connect-v2` flag on, every Settings → Integrations tile showed an `mcp` badge, so the connector's REST-only "Notion API" provider looked the same as its MCP "Notion" provider. Once connected, "Notion API" was renamed "Notion", a connected provider lost its logo and switched categories, and its importer was titled with the featured app's name.

## Root cause

The catalog response carried no capability, and `CatalogRow` and `LeftoverRow` hardcoded `kind="mcp"`. The REST-only provider's id is `notion`, a featured slug, so once held it rendered as Macro's featured Notion row, whose name and categories are fixed constants. Connected rows took categories from fixed defaults, not the catalog; the bundled logo lookup knew `notion` but not `notion-mcp`; the importer took the provider name from Macro's import config, keyed by slug.

## Fix

The ConnectV2 catalog entry carries its provider's surfaces (`surfaces_of` over the connector's providers) as an optional `surfaces` on `CatalogApp`. With the flag on, catalog, connected and featured rows badge by surfaces, featured rows take the connection's name, connected rows take the catalog's categories, bundled logos fall back from a `-mcp`/`-api` slug to the app's, and the importer uses the row's name. Flag off, nothing changes.

## How it was found

A dev check of the integrations cutover with the flag on, then a local cutover run.

## Prevention

`catalog_entries_carry_what_each_provider_offers` (connector source), `entries_carry_the_providers_surfaces_and_github_none` (directory) and `a_catalog_app_says_what_it_offers_only_when_its_source_does` (DTO); web `badges.test.tsx` (badges, featured name and categories, connected categories, logo fallback) and `import-action.test.tsx` (importer name).

## Prior art

- [#9585](https://github.com/macro-inc/macro/pull/9585) `postmortems/2026/2026-11-04-pr9585-show-the-catalog-logo-on-connected-app-rows.md`: connected rows take the catalog's logo by slug; this extends the bundled fallback to surface-suffixed connector slugs.

---
pr: 14568
title: "fix(onboarding): offer only apps Macro serves natively"
date: 2026-12-07
area: "onboarding"
crates:
  - "web"
  - "connectors"
  - "sdk"
paths:
  - "apps/web/src/features/onboarding/core/tools.test.ts"
  - "apps/web/src/features/onboarding/core/tools.ts"
  - "apps/web/src/features/onboarding/primitives/tools.test.ts"
  - "apps/web/src/features/onboarding/primitives/tools.ts"
  - "apps/web/src/features/onboarding/queries/tool-catalog.test.ts"
  - "apps/web/src/features/onboarding/queries/tool-catalog.ts"
  - "apps/web/src/lib/queries/connectors/catalog.ts"
  - "apps/web/src/lib/queries/connectors/index.ts"
  - "apps/web/src/lib/queries/connectors/keys.ts"
  - "apps/web/src/lib/service-clients/service-cognition/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/connectors.test.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/browseConnectorCatalogParams.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/integrations/connectors/core/src/discovery.rs"
  - "crates/integrations/connectors/inbound/src/axum_router.rs"
  - "crates/integrations/connectors/inbound/src/axum_router/test.rs"
  - "crates/integrations/connectors/inbound/src/dto.rs"
  - "crates/integrations/connectors/inbound/src/test_support.rs"
  - "crates/integrations/connectors/inbound/src/toolset.rs"
  - "crates/integrations/connectors/outbound/src/composition.rs"
  - "crates/integrations/connectors/outbound/src/composition/test.rs"
  - "crates/integrations/connectors/outbound/src/fake/discovery_test.rs"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "postmortems/2026/2026-12-07-pr14568-offer-only-apps-macro-serves-natively.md"
severity: user-facing
source: written
---

# fix(onboarding): offer only apps Macro serves natively

[#14568](https://github.com/macro-inc/macro/pull/14568), merged 2026-12-07.

## Symptom

With Pipedream down, most tiles on onboarding's "Connect your tools" step (Slack, Figma, Intercom, HubSpot, QuickBooks, Xero, Shopify, Mailchimp, Asana) failed with "Failed to connect", and Zendesk's opened a vendor error page.

## Root cause

The step's featured list was hardcoded from Pipedream's directory (slugs and Pipedream-hosted icons), and the grid below it browsed the full catalog, which includes Pipedream's directory and Macro Connect's apps. Nothing limited onboarding to apps a native source can connect.

## Fix

`GET /connectors/catalog?native=true` lists only the overlaid vendor MCP apps and GitHub's account link (a native directory built without Connect's catalog). Onboarding browses and searches that scope, and its featured tiles are twelve native apps verified to start a connection, named and iconed from `native_apps.json`.

## How it was found

Running onboarding on a local stack with Pipedream answering 503 and clicking each tile; Dropbox (refuses dynamic client registration) and Zendesk (needs an account subdomain) were found the same way and left out.

## Prevention

A web test checks every featured tile against `native_apps.json`; Rust tests cover the native scope in the catalog service, the route and the composed services; a client test checks the query string.

## Prior art

- [#8042](https://github.com/macro-inc/macro/pull/8042): introduced the hardcoded featured list and Pipedream logos removed here; kept its GitHub-through-the-account-link routing.
- [#11840](https://github.com/macro-inc/macro/pull/11840): overlays whose servers refuse Macro's client were dropped (Figma among them); the same reason keeps Dropbox off the featured list.
- [#11602](https://github.com/macro-inc/macro/pull/11602): native apps must never need a Pipedream lookup; the native scope never calls Pipedream.
- [#9500](https://github.com/macro-inc/macro/pull/9500), [#9496](https://github.com/macro-inc/macro/pull/9496): native and Connect apps must be told apart explicitly; the native scope builds its directory without Connect's catalog.

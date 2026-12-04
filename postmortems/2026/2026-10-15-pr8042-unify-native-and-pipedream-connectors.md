---
pr: 8042
title: "fix(onboarding): unify native and Pipedream connectors"
date: 2026-10-15
area: "onboarding"
crates:
  - "agent_harness"
  - "mcp_client"
  - "mcp_select"
  - "onboarding"
  - "src"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/web/src/features/onboarding/browser-test/README.md"
  - "apps/web/src/features/onboarding/browser-test/fixture-page.ts"
  - "apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/airtable_oauth.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/asana.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/calendly_v2.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/figma.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/github.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/google_drive.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/google_sheets.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/hubspot.svg"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/intercom.svg"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/linear.svg"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/mailchimp.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/mysql.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/notion.svg"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/posthog.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/quickbooks.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/shopify.svg"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/slack.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/stripe.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/supabase.svg"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/trello.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/xero_accounting_api.png"
  - "apps/web/src/features/onboarding/browser-test/public/connector-icons/zendesk.png"
  - "apps/web/src/features/onboarding/browser-test/screenshots/connector-grid.png"
  - "apps/web/src/features/onboarding/browser-test/screenshots/google-search.png"
  - "apps/web/src/features/onboarding/components/tool-tile.tsx"
  - "apps/web/src/features/onboarding/context/onboarding-context.tsx"
  - "apps/web/src/features/onboarding/core/tools.ts"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/primitives/tools.test.ts"
  - "apps/web/src/features/onboarding/primitives/tools.ts"
  - "apps/web/src/features/onboarding/queries/connected-tools.test.ts"
  - "apps/web/src/features/onboarding/queries/connected-tools.ts"
  - "apps/web/src/features/onboarding/queries/tool-catalog.test.ts"
  - "apps/web/src/features/onboarding/queries/tool-catalog.ts"
  - "apps/web/src/features/onboarding/queries/tool-connect.test.ts"
  - "apps/web/src/features/onboarding/queries/tool-connect.ts"
  - "apps/web/src/features/onboarding/tests/connector-icons.json"
  - "apps/web/src/features/onboarding/tests/connector-icons.ts"
  - "apps/web/src/features/onboarding/tests/fake-onboarding-context.ts"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.tsx"
  - "apps/web/src/features/onboarding/views/tools-step.test.tsx"
  - "apps/web/src/features/onboarding/views/tools-step.tsx"
  - "apps/web/src/features/tours/ViewTour.test.tsx"
  - "apps/web/src/features/tours/core/connected-tools.ts"
  - "apps/web/src/lib/core/component/AI/constant/mcpServers.ts"
  - "apps/web/src/lib/core/pipedream/ConnectorIcon.test.tsx"
  - "apps/web/src/lib/core/pipedream/ConnectorIcon.tsx"
  - "apps/web/src/lib/queries/auth/github-link.test.ts"
  - "apps/web/src/lib/queries/auth/github-link.ts"
  - "apps/web/src/lib/queries/mcp-servers.ts"
  - "apps/web/src/lib/queries/pipedream-connectors.ts"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/outbound/egress.rs"
  - "crates/agent_harness/src/outbound/egress/test.rs"
  - "crates/mcp_client/src/domain/service/toolset.rs"
  - "crates/mcp_select/Cargo.toml"
  - "crates/mcp_select/src/lib.rs"
  - "crates/mcp_select/src/selection.rs"
  - "crates/mcp_select/src/selection/test.rs"
  - "crates/mcp_select/src/test.rs"
  - "crates/onboarding/src/domain/service.rs"
  - "docs/agent-guide/login.md"
  - "docs/runbooks/slack-live-channel-import.md"
severity: user-facing
source: enriched
---

# fix(onboarding): unify native and Pipedream connectors

[#8042](https://github.com/macro-inc/macro/pull/8042), merged 2026-10-15.

## Symptom

The onboarding catalog could show duplicate connectors, hide native tools after a catalog connection, or route a native connection through the wrong flow.

## Root cause

The onboarding catalog and agent tool selection treated native and catalog connections separately without a shared selection policy.

## Fix

The onboarding catalog combines the connection sources and routes actions by connector type. `crates/mcp_select` supplies shared connector selection for agent tools, and the onboarding tile reflects connection loading, error, and connection state.

## How it was found

_not recorded_

## Prevention

`onboarding.browser.e2e.ts` and the onboarding `tool-catalog`, `connected-tools`, and `tool-connect` tests cover the catalog and connection flows. `mcp_select/src/selection/test.rs` covers tool selection.

## Prior art

- [#5905](https://github.com/macro-inc/macro/pull/5905): Changed ordering and discovery in the same connector catalog.

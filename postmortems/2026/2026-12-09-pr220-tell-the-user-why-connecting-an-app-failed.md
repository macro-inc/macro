---
pr: 220
title: "fix(connectors): tell the user why connecting an app failed"
date: 2026-12-09
area: "connectors"
crates:
  - "connectors"
  - "import_notion"
  - "web"
  - "sdk"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/web/src/features/block-agent/primitives/create-connector-continuation.ts"
  - "apps/web/src/features/connector-import/views/import-dialog.tsx"
  - "apps/web/src/features/granola-connect/primitives/create-granola-connection.ts"
  - "apps/web/src/features/import-jobs/views/import-jobs-tray.tsx"
  - "apps/web/src/features/onboarding/queries/tool-connect.ts"
  - "apps/web/src/features/settings/connections/integrations-view.test.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "apps/web/src/features/settings/connections/model.ts"
  - "apps/web/src/features/settings/connections/slack-channel-import/SlackChannelImportFlow.tsx"
  - "apps/web/src/features/slack-import/slack-import.test.tsx"
  - "apps/web/src/features/slack-import/slack-import.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ConnectApp.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ConnectApp.tsx"
  - "apps/web/src/lib/core/connectors/connect-action.ts"
  - "apps/web/src/lib/core/connectors/connect-failure.test.ts"
  - "apps/web/src/lib/core/connectors/connect-failure.ts"
  - "apps/web/src/lib/core/connectors/pendingConnect.ts"
  - "apps/web/src/lib/i18n/locales/en/settings-integrations.ts"
  - "apps/web/src/lib/service-clients/service-cognition/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/connector-errors.ts"
  - "apps/web/src/lib/service-clients/service-cognition/connectors.test.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/connectErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/connectErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/upstreamErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/upstreamErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/importers/import_notion/outbound/src/connected.rs"
  - "crates/integrations/connectors/core/Cargo.toml"
  - "crates/integrations/connectors/core/src/models.rs"
  - "crates/integrations/connectors/core/src/ports.rs"
  - "crates/integrations/connectors/core/src/service.rs"
  - "crates/integrations/connectors/inbound/Cargo.toml"
  - "crates/integrations/connectors/inbound/src/axum_router.rs"
  - "crates/integrations/connectors/inbound/src/axum_router/test.rs"
  - "crates/integrations/connectors/inbound/src/dto.rs"
  - "crates/integrations/connectors/inbound/src/managed.rs"
  - "crates/integrations/connectors/outbound/Cargo.toml"
  - "crates/integrations/connectors/outbound/src/connector.rs"
  - "crates/integrations/connectors/outbound/src/connector/source.rs"
  - "crates/integrations/connectors/outbound/src/connector/source/test.rs"
  - "crates/integrations/connectors/outbound/src/fake.rs"
  - "crates/integrations/connectors/outbound/src/fake/source.rs"
  - "packages/sdk/generated/cognition/index.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "postmortems/2026/2026-12-09-pr220-tell-the-user-why-connecting-an-app-failed.md"
severity: user-facing
source: written
---

# fix(connectors): tell the user why connecting an app failed

[#220](https://github.com/macro-inc/macro-internal/pull/220).

## Symptom

Connecting an app through the connection service failed with a bare 500 `{"message":"the connectors service failed"}`, and the web showed at most a generic "Failed to connect" toast, so users could not tell an outage from a problem on Macro's side or a consent to redo.

## Root cause

`ConnectorSource::start_connect` and `finish_redirect` turned every `connector_client::Error` (unavailable, rate limited, an OAuth refusal of the pushed authorization request) into a plain report, which `refusal_error` mapped to `ConnectorsError::Internal` and the router answered 500 without a code.

## Fix

`connect_failure` classifies the client error: unavailable or rate limited becomes an `UpstreamError` (503 `upstream_unavailable` / `upstream_rate_limited`), `access_denied` / `invalid_grant` a `RefusedConnect` (`reconnect_required`), any other OAuth refusal or invalid request `SourceRefusal::Misconfigured` (502 `connect_misconfigured`). The web's `connectorErrorResponse` reads both bodies and `connectFailureMessage` shows a message per code, keeping each surface's fallback.

## How it was found

A local cutover run against a connector with an unregistered redirect URI and an unknown client signing key; the connect answered 500 and the UI showed no reason.

## Prevention

Router tests for each code, source tests against a stand-in connector refusing or failing PAR, and web tests that each code shows its message and an unknown one the fallback.

## Prior art

- PR 182: answers a Pipedream outage as 503 `upstream_unavailable`; this change reuses its `ConnectorsError::Upstream` and web mapping.
- PR 14505: the outage-flag message on the release line's connect flow.

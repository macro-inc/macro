---
pr: 182
title: "fix(connectors): answer a Pipedream outage as 503 and say so when connecting"
date: 2026-12-08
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
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/upstreamErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/upstreamErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/importers/import_notion/outbound/src/connected.rs"
  - "crates/integrations/connectors/core/Cargo.toml"
  - "crates/integrations/connectors/core/src/catalog.rs"
  - "crates/integrations/connectors/core/src/catalog/test.rs"
  - "crates/integrations/connectors/core/src/models.rs"
  - "crates/integrations/connectors/core/src/service.rs"
  - "crates/integrations/connectors/inbound/Cargo.toml"
  - "crates/integrations/connectors/inbound/src/axum_router.rs"
  - "crates/integrations/connectors/inbound/src/axum_router/test.rs"
  - "crates/integrations/connectors/inbound/src/lib.rs"
  - "crates/integrations/connectors/inbound/src/managed.rs"
  - "crates/integrations/connectors/inbound/src/managed/test.rs"
  - "crates/integrations/connectors/inbound/src/outage.rs"
  - "crates/integrations/connectors/inbound/src/outage/test.rs"
  - "crates/integrations/connectors/inbound/src/toolset.rs"
  - "crates/integrations/connectors/inbound/src/toolset/test.rs"
  - "crates/integrations/connectors/outbound/AGENTS.md"
  - "crates/integrations/connectors/outbound/Cargo.toml"
  - "crates/integrations/connectors/outbound/src/app_directory.rs"
  - "crates/integrations/connectors/outbound/src/fake.rs"
  - "crates/integrations/connectors/outbound/src/fake/source.rs"
  - "crates/integrations/connectors/outbound/src/lib.rs"
  - "crates/integrations/connectors/outbound/src/pipedream/api.rs"
  - "crates/integrations/connectors/outbound/src/pipedream/api/test.rs"
  - "crates/integrations/connectors/outbound/src/pipedream/source.rs"
  - "packages/sdk/generated/cognition/index.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
  - "postmortems/2026/2026-12-08-pr182-answer-a-pipedream-outage-as-503-and-say-so-when-connecting.md"
severity: user-facing
source: written
---

# fix(connectors): answer a Pipedream outage as 503 and say so when connecting

[#182](https://github.com/macro-inc/macro-internal/pull/182).

## Symptom

During a Pipedream outage, connecting any Pipedream-backed app (Linear,
Notion, Slack, ...) failed at once with HTTP 500 and the web showed a
generic "Failed to connect linear" toast, naming the app by its slug. Users
could not tell the failure was temporary. The outage flag added since
(#14505) swaps in a provider message, but only once someone turns it on.

## Root cause

`PipedreamClient`'s `error_for_status` turned every non-2xx answer, 5xx and
429 included, into a plain `anyhow` error, and transport failures stayed
plain too. The source converted them to an opaque report, so the service saw
`ConnectorsError::Internal` and the route answered 500, against CS-19. The web
had no way to tell an outage from a bug, and the Integrations page's toast
used the requested slug instead of the app's name.

## Fix

The Pipedream client puts an `UpstreamError` on a 5xx, 429 or unanswered
call (the OAuth token fetch too), `connectors_outbound::reported` keeps it on
top of the report, and `ConnectorsError::from` turns it into
`ConnectorsError::Upstream`. The `/connectors` and
`/teammates/{account}/connectors` routes answer it with `UpstreamError`'s 503
and `UpstreamErrorResponse`, whose message names the app where the route
knows it ("Asana can't be connected right now"), and agent tools as
unavailable. The cognition client
maps that answer to `CONNECTOR_UPSTREAM_UNAVAILABLE`, and `connectFailureMessage`
puts it ahead of the outage flag and each surface's fallback: "Linear can't be
connected right now. Try again in a few minutes." The Integrations page names
the app.

## How it was found

Linear failing to connect during the incident; the connect route's traces
showed 500s with "Pipedream API returned 503 Service Unavailable" from the
app lookup, every Pipedream call failing at once, and Pipedream's status page
reporting a major outage of its Connect API.

## Prevention

Wiremock tests in `outbound/src/pipedream/api/test.rs` (503 on the app lookup
and on the token, 429 with its delay, an unreachable host are outages; a 400
is not), router tests that connect and complete over a down Pipedream answer
503 with `upstream_unavailable` (owner and teammate routes), a test that the
agent tool answers an outage as unavailable, and unit tests of the web's
classification and message order (`connect-failure.test.ts`).

## Prior art

- [#8225](https://github.com/macro-inc/macro/pull/8225): introduced
  `upstream_error` and CS-19 for auth and GitHub; the same collapse of
  provider failures into internal errors, now fixed for Pipedream.
- [#12490](https://github.com/macro-inc/macro/pull/12490): a provider account
  outage reported generically; say the service is unavailable instead.
- [#10684](https://github.com/macro-inc/macro/pull/10684): a provider outage
  is transient, not terminal; surface it as retryable.
- [#14505](https://github.com/macro-inc/macro/pull/14505): the outage flag's
  connect message, which this keeps for failures the server can't classify.

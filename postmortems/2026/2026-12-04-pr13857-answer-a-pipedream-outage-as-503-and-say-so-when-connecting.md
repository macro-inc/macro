---
pr: 13857
title: "fix(connectors): answer a Pipedream outage as 503 and say so when connecting"
date: 2026-12-04
area: "connectors"
crates:
  - "connectors"
  - "import_notion"
  - "web"
  - "sdk"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/primitives/create-connector-continuation.ts"
  - "apps/web/src/features/connector-import/views/import-dialog.tsx"
  - "apps/web/src/features/granola-connect/primitives/create-granola-connection.ts"
  - "apps/web/src/features/onboarding/queries/tool-connect.ts"
  - "apps/web/src/features/settings/connections/integrations-view.test.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "apps/web/src/features/settings/connections/model.ts"
  - "apps/web/src/features/settings/connections/slack-channel-import/SlackChannelImportFlow.tsx"
  - "apps/web/src/features/slack-import/slack-import.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ConnectApp.tsx"
  - "apps/web/src/lib/core/connectors/connect-action.ts"
  - "apps/web/src/lib/core/connectors/pendingConnect.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/connectors.ts"
  - "apps/web/src/lib/queries/connectors/connect-failure.test.ts"
  - "apps/web/src/lib/queries/connectors/connect-failure.ts"
  - "apps/web/src/lib/queries/connectors/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/connector-errors.ts"
  - "apps/web/src/lib/service-clients/service-cognition/connectors.test.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/upstreamErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/upstreamErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/connectors/AGENTS.md"
  - "crates/connectors/Cargo.toml"
  - "crates/connectors/src/domain/models.rs"
  - "crates/connectors/src/domain/service.rs"
  - "crates/connectors/src/fake.rs"
  - "crates/connectors/src/fake/source.rs"
  - "crates/connectors/src/inbound/axum_router.rs"
  - "crates/connectors/src/inbound/axum_router/test.rs"
  - "crates/connectors/src/inbound/managed.rs"
  - "crates/connectors/src/inbound/managed/test.rs"
  - "crates/connectors/src/inbound/toolset.rs"
  - "crates/connectors/src/inbound/toolset/test.rs"
  - "crates/connectors/src/outbound.rs"
  - "crates/connectors/src/outbound/app_directory.rs"
  - "crates/connectors/src/outbound/pipedream/api.rs"
  - "crates/connectors/src/outbound/pipedream/api/test.rs"
  - "crates/connectors/src/outbound/pipedream/source.rs"
  - "crates/import_notion/src/outbound/connected.rs"
  - "packages/sdk/generated/cognition/index.ts"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
severity: user-facing
source: written
---

# fix(connectors): answer a Pipedream outage as 503 and say so when connecting

[#13857](https://github.com/macro-inc/macro/pull/13857), merged 2026-12-04.

## Symptom

During a Pipedream outage, connecting any Pipedream-backed app (Linear,
Notion, Slack, ...) failed at once with HTTP 500 and the web showed a
generic "Failed to connect linear" toast, naming the app by its slug. Users
could not tell the failure was temporary.

## Root cause

`PipedreamClient`'s `error_for_status` turned every non-2xx answer, 5xx and
429 included, into a plain `anyhow` error, and transport failures stayed
plain too. The source converted them to an opaque report, so the domain saw
`ConnectorsError::Internal` and the route answered 500, against CS-19. The web
had no way to tell an outage from a bug, and the Integrations page's toast
used the requested slug instead of the app's name.

## Fix

The Pipedream client puts an `UpstreamError` on a 5xx, 429 or unanswered
call (the OAuth token fetch too), `outbound::reported` keeps it on top of the
report, and `ConnectorsError::from` turns it into `ConnectorsError::Upstream`.
The `/connectors` and `/teammates/{account}/connectors` routes answer it with
`UpstreamError`'s 503 and `UpstreamErrorResponse`, agent tools as
unavailable. The cognition client maps that answer to
`CONNECTOR_UPSTREAM_UNAVAILABLE`, and one helper (`connectFailureMessage`)
gives the connect toasts: "Linear can't be connected right now.
Try again in a few minutes." The Integrations page names the app.

## How it was found

A user report of Linear failing to connect; the connect route's traces showed
500s with "Pipedream API returned 503 Service Unavailable" from the app
lookup, every Pipedream call failing at once, and Pipedream's status page
reporting a major outage of its Connect API.

## Prevention

Wiremock tests in `outbound/pipedream/api/test.rs` (503 on the app lookup and
on the token, 429 with its delay, an unreachable host are outages; a 400 is
not), a router test that a connect and complete over a down Pipedream answer
503 with `upstream_unavailable`, a test that the agent tool answers an outage as unavailable, a
teammate route's 503, and unit tests of the web's classification and toast
text.

## Prior art

- [#8225](https://github.com/macro-inc/macro/pull/8225): introduced
  `upstream_error` and CS-19 for auth and GitHub; the same collapse of
  provider failures into internal errors, now fixed for Pipedream.
- [#12490](https://github.com/macro-inc/macro/pull/12490): a provider account
  outage reported generically; say the service is unavailable instead.
- [#10684](https://github.com/macro-inc/macro/pull/10684): a provider outage
  is transient, not terminal; surface it as retryable.

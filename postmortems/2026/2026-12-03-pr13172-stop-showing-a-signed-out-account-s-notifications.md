---
pr: 13172
title: "fix(notifications): stop showing a signed-out account's notifications"
date: 2026-12-03
area: "notifications"
crates:
  - "authentication_service"
  - "document_storage_service"
  - "macro_auth"
  - "macro_cors"
  - "sdk"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/auth/logout-stores.test.ts"
  - "apps/web/src/lib/core/auth/logout.test.ts"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "apps/web/src/lib/core/auth/push-registration-lifecycle.ts"
  - "apps/web/src/lib/core/auth/session-refresh.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.spec.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/graphql-notification-receipt.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-socket-identity.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-socket-identity.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/socket-viewer.graphql"
  - "apps/web/src/routes/use-sync-login-cookie.test.ts"
  - "apps/web/src/routes/use-sync-login-cookie.ts"
  - "crates/macro_auth/src/middleware/decode_jwt.rs"
  - "crates/macro_auth/src/middleware/decode_jwt/fusionauth_access_token_test.rs"
  - "crates/macro_cors/src/lib.rs"
  - "docs/agent-guide/login.md"
  - "docs/agent-guide/notifications.md"
  - "packages/sdk/generated/auth/index.ts"
  - "packages/sdk/generated/auth/sdk.gen.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/logout.rs"
  - "services/authentication_service/src/api/logout/test.rs"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/api/graphql_soup/websocket/test.rs"
severity: user-facing
source: enriched
---

# fix(notifications): stop showing a signed-out account's notifications

[#13172](https://github.com/macro-inc/macro/pull/13172), merged 2026-12-03.

## Symptom

After changing accounts in the desktop app, an OS notification could still arrive for the signed-out account.

## Root cause

Logout depended on an unexpired access token, refresh could race cookie clearing, and the Soup socket's lifetime was keyed on signed-in state without verifying the current account.

## Fix

Logout clears credentials without requiring an active access token and coordinates with in-flight refreshes. `graphql-soup-socket-identity.ts` verifies the current viewer before accepting realtime updates.

## How it was found

A user reported a notification for the previous desktop account, and production logs showed many logout requests failing with unauthorized responses.

## Prevention

The web logout and `graphql-soup-socket-identity.test.ts` suites, `services/authentication_service/src/api/logout/test.rs`, and the document storage GraphQL websocket tests cover account and socket transitions.

## Prior art

None found.

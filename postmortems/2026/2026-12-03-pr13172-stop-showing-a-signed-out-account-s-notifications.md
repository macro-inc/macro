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
source: backfilled
---

# fix(notifications): stop showing a signed-out account's notifications

[#13172](https://github.com/macro-inc/macro/pull/13172), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

After signing out of the desktop app and signing in as another account, a
user still received an OS notification addressed to the account they had
signed out of. Task: https://macro.com/app/task/01a23234-3e9f-7815-9ad3-e2bf5319594d

The desktop app registers no push device (the backend's device types are
iOS, Android and iOS VoIP). It shows notifications only while it runs,
from live `notificationUpdates` patches on the Soup GraphQL websocket,
which the server scopes to the account that authenticated the socket's
upgrade. Nothing on the client checked that this was the signed-in
account, so a socket authenticated as the previous account would show
that account's notifications. Mobile is a separate path that already
unregisters its push tokens at logout and binds pushes to their recipient.

Three defects let the signed-out account's credentials or socket survive:

- `POST /logout` required a valid access token. Most sign-outs happen
  after it expired (it lives an hour and nothing refreshes it on a
  timer), so the server answered 401 and cleared nothing: 290 of 467
  production logouts over 14 days. Both cookies stayed on the device,
  with a refresh token that still worked.
- Signing out did not stop session refreshes first. The Soup websocket
  refreshes on every reconnect, and a refresh landing after the server
  cleared the cookies could write the old account's back.
- The Soup websocket was keyed on a signed-in flag, not the account, so a
  login as another account without a sign-out kept the old account's
  socket.

Which of these produced the reported case is not proven. This change
fixes all three, gates notifications on the socket's account on every
platform, and records the evidence to tell if it recurs.

## Fix

```
graphql-ws connected ──► SocketViewer { user { id } } over that socket
                              │
     notification patches ──► held ─┬─ same as signed-in account ─► delivered
                                    ├─ another account ─► dropped, socket terminated
                                    │                     (reconnects, ≤3 in a row)
                                    ├─ error / empty / 5 s ─► delivered (never silenced),
                                    │                     unless already mismatched: dropped, reconnect
                                    └─ socket closes or is replaced first ─► dropped
signed-in account changes under an open socket ──► checked again
login replacing the session ──► no account until the new one is read: held, no timeout
```

A dropped patch stays on the server; this device skips what it drives
(banner, sound, the inbox refetch) until the inbox next refetches.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/auth/logout-stores.test.ts`
- `apps/web/src/lib/core/auth/logout.test.ts`
- `apps/web/src/lib/core/util/fetchWithToken.spec.ts`
- `apps/web/src/lib/service-clients/service-auth/client.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup-socket-identity.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`
- `apps/web/src/routes/use-sync-login-cookie.test.ts`
- `crates/macro_auth/src/middleware/decode_jwt/fusionauth_access_token_test.rs`

## Prior art

_not recorded_

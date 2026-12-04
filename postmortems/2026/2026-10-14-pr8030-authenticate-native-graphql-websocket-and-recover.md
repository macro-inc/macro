---
pr: 8030
title: "fix(realtime): authenticate native GraphQL websocket and recover in place"
date: 2026-10-14
area: "realtime"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/patches/graphql-ws%406.2.0.patch"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-ws-recovery.test.ts"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "package.json"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.test.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.ts"
severity: user-facing
source: backfilled
---

# fix(realtime): authenticate native GraphQL websocket and recover in place

[#8030](https://github.com/macro-inc/macro/pull/8030), merged 2026-10-14.

## Symptom

On iOS, live updates (activity, Soup, notifications) never connected. When they did drop, they stayed dead until the app was refreshed.

## Root cause

_not recorded_

## Fix

- **Native transport:** `TauriWebSocketWrapper` is exported with static state constants. It sends one subprotocol as `Sec-WebSocket-Protocol` (tungstenite rejects a handshake whose response doesn't select it) and throws on multiple, since the plugin can't report which one was chosen. graphql-ws uses it on Tauri for cookie auth. The bearer and browser paths are unchanged.
- **Adapter lifecycle:** `close()` while connecting reports a 1006 closure and drops the late connection. Local close sends the requested code/reason and reports exactly one close event (`closeReported` guard). This also makes heartbeat-triggered reconnects of the collaboration `Websocket` on Tauri reliable, because they relied on that close event.
- **graphql-ws patch** (`apps/web/patches/user@example.com`, 4 lines × 2 builds): add `.catch` to the connect IIFE, which clears `connecting` and calls `denied(error)`, so the rejection reaches the normal retry/error path.
- **Retry policy:** transient failures retry without limit. `waitToRetryGraphqlSoupWebSocket` keeps graphql-ws's randomized backoff, caps it at 60 s, and ends the wait early on foreground, `online`, or a native network-path transition to online. The URL resolver now takes `fetchToken`'s `Result`: `UNAUTHORIZED` is definitive and ends live updates; anything else throws the retryable `GraphqlSoupWebSocketAuthUnavailableError`.
- **Definitive failures:** when urql ends a subscription (final `hasNext: false`), the lifecycle reattaches the set on the next foreground/online signal, not on a timer. A generation counter ignores stale callbacks, so a reattach never duplicates live subscriptions. The toast is shown once per outage and resets on reconnect.

## How it was found

_not recorded_

## Prevention

- New `graphql-ws-recovery.test.ts` runs the **real patched graphql-ws client** over the native adapter with a fake plugin. It covers an initial cookie-refresh outage retrying and connecting, a rejected session ending instead of hanging, `connection_init → connection_ack → subscribe → next → complete` with `graphql-transport-ws` in the handshake headers, and reconnecting after the idle socket's lazy close. Without the patch, the two auth cases fail with "subscription stayed pending". With the old adapter, the two transport cases fail.
- New `tauri-websocket.test.ts`: subprotocol header and `protocol`, rejecting multiple protocols, no late `open` after `close()`, one closure on connect failure after close, requested close code, and echoed/server closes reported once. 5 of its 9 tests fail on the old adapter; the other 4 check that existing behavior is preserved.
- `graphql-soup-websocket.test.ts`: cookie-refresh classification, capped and early-woken retry wait, and lifecycle reattach (no timer, no duplicates, stale results ignored, disposal).
- `bun run test` in `packages/collaboration` (336 passed), web `service-clients` project (358 passed), web `bun run check` type-check, collaboration type-check, `just check`.
- **Not verified natively.** No iOS simulator was available here. Reviewers should check on iOS: live updates connect at launch (no 401 in the native log); toggling airplane mode or an API outage for over a minute, then restoring, resubscribes without a reload; and backgrounding/foregrounding reconnects promptly.

## Prior art

_not recorded_

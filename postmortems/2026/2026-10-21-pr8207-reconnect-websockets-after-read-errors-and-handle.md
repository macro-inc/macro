---
pr: 8207
title: "fix(tauri): reconnect websockets after read errors and handle dropped IPC promises"
date: 2026-10-21
area: "tauri"
crates:
  - "collaboration"
  - "web"
paths:
  - ".agents/rules/web/architecture.md"
  - "apps/web/src/features/settings/Account.tsx"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/tauri/http-plugin.test.ts"
  - "apps/web/src/lib/tauri/native-updates.ts"
  - "apps/web/src/lib/tauri/navigation.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.test.ts"
  - "packages/collaboration/src/websocket/platform/tauri-websocket.ts"
  - "rules/ast-grep/ts-tauri-ipc-promise-handled.yml"
  - "rules/ast-grep/tsx-tauri-ipc-promise-handled.yml"
severity: user-facing
source: backfilled
---

# fix(tauri): reconnect websockets after read errors and handle dropped IPC promises

[#8207](https://github.com/macro-inc/macro/pull/8207), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

This PR fixes two bug classes in the Tauri apps (iOS, Android, desktop).

**Websocket messages the handler doesn't recognize break the connection.** About 72 users and 300 sessions are affected.
- When a read fails, the forked websocket plugin sends the error text as a bare string and ends the stream.
- `tauri-websocket.ts` matched incoming messages with `.exhaustive()`, so any message outside the known union threw `NonExhaustiveError`.
- The throw happened inside Tauri's `Channel` callback, which has two effects:
  - `error` and `close` never fired, so the socket stayed `OPEN` with no reader until a send happened to fail.
  - The Channel never advanced past that message, so every later message stalled.
- #8354 on main now routes read-error strings into `handleFailure`. Native builds without the replay envelope still send `undefined`, and future plugin versions can add message types; both still threw.

PostHog, last 7 days, events by message:

| Message | Events |
| --- | --- |
| "Socket is not connected" | 1,123 |
| "Connection reset without closing handshake" | 191 |
| "connection abort" | 108 |
| "timed out" | 74 |
| "TLS close_notify" | 38 |
| "Connection reset by peer" | 38 |
| `undefined` | 29 |
| "Can't assign requested address" | 28 |

**Resource-id unhandled rejections** ("The resource id N is invalid", about 193 users).
- The only JS-reachable resource-id calls are plugin-http's `fetch_cancel` and `fetch_cancel_body`. The #7897 patch already catches both.
- No session running a patched bundle (39 sessions) shows a rejection after that bundle loads. The remaining events come from native builds whose embedded frontend predates #7897: they reject before the OTA bundle loads, and the volume will shrink as those builds update.
- The wider class is still present: Tauri IPC promises dropped during teardown. `UnlistenFn` is typed `() => void` but returns the `plugin:event|unlisten` invoke promise. The floating-promise lint cannot see that promise, so a bare `unlisten()` still drops a rejection.

## Fix

```
plugin Channel ──▶ toEnvelope ──▶ deliver (dedupe by seq; listener throws are caught)
                                   │
          match(message: unknown) ─┼─ string          ──▶ handleFailure('receive'): telemetry span,
                                   │                      then failConnection (error, close 1006)
                                   ├─ Text / Binary   ──▶ message event
                                   ├─ Close           ──▶ close (reported once)
                                   ├─ Ping / Pong     ──▶ ignored
                                   └─ otherwise       ──▶ console.warn, ignored
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/host/tauri-host.test.ts`
- `apps/web/src/lib/tauri/http-plugin.test.ts`
- `packages/collaboration/src/websocket/platform/tauri-websocket.test.ts`

## Prior art

_not recorded_

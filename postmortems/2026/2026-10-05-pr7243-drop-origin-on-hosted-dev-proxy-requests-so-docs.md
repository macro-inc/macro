---
pr: 7243
title: "fix(web): drop Origin on hosted dev proxy requests so docs load over HTTPS"
date: 2026-10-05
area: "web"
crates:
  - "web"
paths:
  - "apps/web/scripts/hosted-dev-proxy.test.ts"
  - "apps/web/scripts/hosted-dev-proxy.ts"
severity: user-facing
source: backfilled
---

# fix(web): drop Origin on hosted dev proxy requests so docs load over HTTPS

[#7243](https://github.com/macro-inc/macro/pull/7243), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Docs never load in `bun run dev` after #6429.

sync-service's Durable Object returns 403 before checking auth when a request's `Origin` isn't on its allowlist, and that allowlist only accepts `http://localhost:*` (`services/sync-service/src/durable_object.rs`). Standalone Vite now serves `https://<hostname>:<port>`, and the hosted dev proxy passed the browser's `Origin` through unchanged, because `changeOrigin` only rewrites `Host`. So every document WebSocket was refused.

```
curl -X OPTIONS -H "Origin: $o" https://sync-service-dev3.macroverse.workers.dev/document/<id>/connect
http://localhost:3000     -> 200
https://localhost:3417    -> 403
https://wolf-macro-google:3417 -> 403
(no Origin)               -> 200
```

The proxy already rejects cross-origin requests itself (`isCrossOrigin`). After that check it now drops `Origin` on HTTP and WS requests it forwards, so upstreams see them the way they'd see a server-side client. This works for any dev hostname and needs no backend deploy or allowlist change.

Testing:
- `hosted-dev-proxy.test.ts`: the upstream fixture now echoes `Origin`, and the test asserts it's absent on both HTTP and WS. It failed before the fix and passes after; cross-origin rejections still pass.
- Live, through `bun run dev` on `https://localhost:3417`: a WS upgrade to `/__macro_dev/sync/document/<id>/connect` with a fake token used to fail with 403 at the Origin gate. It now reaches token validation and gets 401, and a foreign origin is still 403. I didn't open a real doc in a signed-in browser: Google SSO rejects non-allowlisted origins, and the email code goes to a real inbox.
- `just check`

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/hosted-dev-proxy.test.ts`

## Prior art

_not recorded_

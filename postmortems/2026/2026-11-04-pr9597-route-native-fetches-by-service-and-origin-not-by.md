---
pr: 9597
title: "fix(tauri): route native fetches by service and origin, not by name"
date: 2026-11-04
area: "tauri"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/platformFetch.test.ts"
  - "apps/web/src/lib/core/util/platformFetch.ts"
severity: user-facing
source: backfilled
---

# fix(tauri): route native fetches by service and origin, not by name

[#9597](https://github.com/macro-inc/macro/pull/9597), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

The Tauri global fetch override sent any URL containing "localhost" to the
webview before the transport's own routing ran. That check existed to keep
Tauri's invoke and local-file endpoints in the webview, but it also matched:

- service URLs on loopback in desktop development, which then skipped the
  native cookie jar that service requests require;
- remote URLs with "localhost" anywhere in them, such as an image URL with
  `?localhost=true`, which left the native transport;
- every request in the native end-to-end fixture, which serves the app from
  localhost, so that suite never exercised native HTTP.

## Fix

```
before: fetch ─▶ Proxy ─┬─ href has "localhost" ─▶ webview
                        └─ else ─▶ createPlatformFetch ─▶ webview | native

after:  fetch ─▶ Proxy ─▶ createPlatformFetch ─▶ webview | native
```

`createPlatformFetch` is now the only place that chooses a transport. It
keeps Tauri's `ipc` and `asset` endpoints in the webview by matching the
exact protocol and host that `convertFileSrc` returns, which covers both
`<name>://localhost` (Apple, Linux) and `http(s)://<name>.localhost`
(Windows, Android).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/platformFetch.test.ts`

## Prior art

_not recorded_

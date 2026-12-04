---
pr: 10527
title: "fix(tauri): release native responses the page drops unread"
date: 2026-11-12
area: "tauri"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/patches/%40tauri-apps%2Fplugin-http%402.5.9.patch"
  - "apps/web/src/lib/tauri/http-plugin.test.ts"
  - "nix-support/node_modules-hashes.json"
severity: user-facing
source: backfilled
---

# fix(tauri): release native responses the page drops unread

[#10527](https://github.com/macro-inc/macro/pull/10527), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The HTTP plugin's JavaScript frees a native response only when its body is read to the end or cancelled. A response the page drops without doing either stays open natively for the life of the app, and its unread data counts against the HTTP/2 flow control that other requests on the connection share.

Releasing it once the page can no longer read it depends on the garbage collector, and in WebKit the published code defeats the collector. Measured in the iOS simulator's webview with forced collections and real native calls:

| | Before | After |
| --- | --- | --- |
| Response read to the end, then dropped | never collected | collected |
| Response dropped unread | never collected, never released natively | collected, released natively |
| Response, clone or reader still held | readable | readable, not released |

So on iOS every response object from a native request stayed alive for the life of the page. Chromium collects all of these, so Android and the desktop apps had only the unread-body problem. How much memory a kept response holds was not measured.

## Fix

Two WebKit behaviours decide the shape of the code:

- WebKit never collects a stream that its own callbacks can reach, including through a closure scope they share with another closure. The published `fetch` makes the body stream's callbacks beside a closure that holds the response.
- The stream's JavaScript object is collected while a response built from it can still be read, so the stream cannot be the thing a registry watches.

```
fetch()                     createBody(responseRid, signal)
  response ─► stream ─► callbacks ─► unread ◄─ FinalizationRegistry (holds the resource id only)
     ▲                      │
     └──── no path back ────┘
```

The callbacks are made in a function of their own and hold only what reading needs. The registry watches `unread`, an object only they hold. It is collected exactly when nothing can read the body any more, and the registry then releases the native response.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/tauri/http-plugin.test.ts`

## Prior art

_not recorded_

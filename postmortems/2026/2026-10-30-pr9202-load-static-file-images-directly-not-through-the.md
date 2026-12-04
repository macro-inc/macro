---
pr: 9202
title: "fix(markdown): load static-file images directly, not through the proxy"
date: 2026-10-30
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/util/imageProxy.test.ts"
  - "apps/web/src/lib/core/util/imageProxy.ts"
severity: user-facing
source: enriched
---

# fix(markdown): load static-file images directly, not through the proxy

[#9202](https://github.com/macro-inc/macro/pull/9202), merged 2026-10-30.

## Symptom

Images uploaded in the task composer could show as missing when the saved task was reopened.

## Root cause

The restored Markdown image loaded through a proxy that requires a session cookie, but its anonymous cross-origin request omitted credentials.

## Fix

Identify the app's static-file URLs in `imageProxy.ts` and load them directly using the file service's CORS support. Stored Markdown can remain unchanged.

## How it was found

_not recorded_

## Prevention

Added coverage in `lib/core/util/imageProxy.test.ts`.

## Prior art

- [#8927](https://github.com/macro-inc/macro/pull/8927): Routed remote Markdown images through the proxy that the static-file path now bypasses.

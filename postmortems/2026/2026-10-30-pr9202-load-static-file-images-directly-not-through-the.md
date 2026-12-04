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
source: backfilled
---

# fix(markdown): load static-file images directly, not through the proxy

[#9202](https://github.com/macro-inc/macro/pull/9202), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Images added in the task composer reach the server as Markdown and come back as URL images, and since #8927 those load through the image proxy, which needs a session cookie that the markdown `` (`crossorigin="anonymous"`) never sends, so the task shows "This image could not be found" even after a reload. Static files are public and send their own CORS headers, so they now load directly, which also repairs existing tasks without rewriting their content. External markdown images fail the same way; fixing those needs credentialed loads checked on native and signed-out pages, so that is left for a follow-up.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/imageProxy.test.ts`

## Prior art

_not recorded_

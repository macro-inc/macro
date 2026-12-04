---
pr: 8148
title: "fix(web): remove app-shell service worker caching"
date: 2026-10-16
area: "web"
crates:
  - "web"
paths:
  - ".agents/rules/web/startup-bundle.md"
  - "apps/web/AGENTS.md"
  - "apps/web/public/sw.js"
  - "apps/web/scripts/retain-recent-builds.sh"
  - "apps/web/src/index.tsx"
  - "apps/web/src/lib/service-worker/register.ts"
  - "apps/web/vite.base.ts"
severity: user-facing
source: backfilled
---

# fix(web): remove app-shell service worker caching

[#8148](https://github.com/macro-inc/macro/pull/8148), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Serve app HTML and assets directly instead of retaining cached app shells through a service worker. Removing registration alone leaves workers already installed in users' browsers active.

## Fix

- Remove worker registration, asset/shell caching, and worker-triggered reloads.
- Keep `/app/sw.js` as a retirement endpoint that clears only its shell/asset caches and unregisters without reloading open tabs. New visitors never register a worker.
- Preserve async Loro WASM loading, HTML preloads, native updates, and deployment retention of older hashed assets.
- Keep deployment scripts, CDN invalidation, and cache policies unchanged. Existing workers retire through normal browser update checks.
- Update startup guidance; omit the dedicated retirement test file as requested.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

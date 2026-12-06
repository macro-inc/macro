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
source: enriched
---

# fix(web): remove app-shell service worker caching

[#8148](https://github.com/macro-inc/macro/pull/8148), merged 2026-10-16.

## Symptom

A browser with the installed app service worker could continue serving a cached app
shell and assets.

## Root cause

The app registered a production service worker that intercepted requests and managed
build refreshes. An installed worker remains active until it is retired.

## Fix

`apps/web/src/index.tsx` removes registration and the app drops its registration module.
`apps/web/public/sw.js` becomes a retirement worker that deletes its owned caches and
unregisters without reloading tabs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

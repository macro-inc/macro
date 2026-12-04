---
pr: 2617
title: "fix(port-maxxing): remove hmr port option to default to same as http port"
date: 2026-04-16
area: "port-maxxing"
crates: []
paths:
  - "js/app/packages/app/vite.base.ts"
severity: user-facing
source: enriched
---

# fix(port-maxxing): remove hmr port option to default to same as http port

[#2617](https://github.com/macro-inc/macro/pull/2617), merged 2026-04-16.

## Symptom

Running multiple local frontends on different HTTP ports could leave their hot-reload connections sharing port 3000.

## Root cause

`createAppViteConfig` forced the HMR port from `process.env.PORT` or 3000 even when the CLI set a different HTTP port.

## Fix

`vite.base.ts` removes the explicit HMR port. Vite can use the selected HTTP port for the hot-reload connection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

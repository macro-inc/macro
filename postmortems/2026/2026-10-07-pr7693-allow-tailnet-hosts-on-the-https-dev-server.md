---
pr: 7693
title: "fix(web): allow tailnet hosts on the HTTPS dev server"
date: 2026-10-07
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/scripts/dev-https.test.ts"
  - "apps/web/scripts/dev-https.ts"
severity: user-facing
source: enriched
---

# fix(web): allow tailnet hosts on the HTTPS dev server

[#7693](https://github.com/macro-inc/macro/pull/7693), merged 2026-10-07.

## Symptom

The Vite HMR websocket returned HTTP 400 through the remote dev HTTPS proxy.

## Root cause

`devHttps` allowed only the machine hostname, while the proxy forwarded a tailnet hostname.

## Fix

`dev-https.ts` adds the `.ts.net` suffix to the allowed hosts. Unrelated hosts remain outside the allowlist.

## How it was found

Remote testing compared module-graph loads over direct HTTPS and the HTTP/2 proxy, and found that the HMR upgrade through the proxy returned 400.

## Prevention

`apps/web/scripts/dev-https.test.ts` checks upgrades for the machine hostname and tailnet domain and rejection of an unrelated hostname.

## Prior art

None found.

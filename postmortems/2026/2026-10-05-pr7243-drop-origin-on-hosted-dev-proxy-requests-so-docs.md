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
source: enriched
---

# fix(web): drop Origin on hosted dev proxy requests so docs load over HTTPS

[#7243](https://github.com/macro-inc/macro/pull/7243), merged 2026-10-05.

## Symptom

Documents did not load through the HTTPS hosted-dev proxy because the upstream sync connection returned HTTP 403.

## Root cause

The proxy passed the HTTPS dev browser origin upstream, while the sync service's dev allowlist used HTTP localhost origins.

## Fix

In `apps/web/scripts/hosted-dev-proxy.ts`, preserve local cross-origin validation and normalize the forwarded HTTP and WebSocket requests for server-side proxying. Keep cookies and request paths intact.

## How it was found

The PR body records HTTP 403 for HTTPS development origins and success for the existing allowed origin.

## Prevention

`apps/web/scripts/hosted-dev-proxy.test.ts` covers the forwarded header behavior for HTTP and WebSocket requests.

## Prior art

- [#6429](https://github.com/macro-inc/macro/pull/6429): Changed local development to serve over HTTPS.

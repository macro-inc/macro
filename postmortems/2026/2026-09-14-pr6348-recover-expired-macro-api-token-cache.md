---
pr: 6348
title: "fix(web): recover expired Macro API token cache"
date: 2026-09-14
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/fetch.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/fetch.ts"
severity: user-facing
source: enriched
---

# fix(web): recover expired Macro API token cache

[#6348](https://github.com/macro-inc/macro/pull/6348), merged 2026-09-14.

## Symptom

A long-lived tab could fail to reconnect after a token expired or a token fetch failed.

## Root cause

`client.ts` and `fetch.ts` compared JWT expiry and wall-clock time in mismatched units. A rejected `macroApiTokenPromise` stayed cached.

## Fix

Normalize expiration to milliseconds in the auth client and compare it with `Date.now()`. Evict the rejected in-flight request so later calls can retry.

## How it was found

_not recorded_

## Prevention

`client.test.ts` and `fetch.test.ts` cover expiry parsing, expired-token refresh, and concurrent request deduplication.

## Prior art

None found.

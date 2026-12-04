---
pr: 2293
title: "fix(analytics): incorrect proxy url"
date: 2026-03-31
area: "analytics"
crates: []
paths:
  - "js/analytics-proxy/src/index.ts"
  - "js/analytics-proxy/wrangler.jsonc"
  - "js/app/packages/app/lib/analytics/analytics.ts"
severity: user-facing
source: enriched
---

# fix(analytics): incorrect proxy url

[#2293](https://github.com/macro-inc/macro/pull/2293), merged 2026-03-31.

## Symptom

_not recorded_

## Root cause

`initializePosthog` in `js/app/packages/app/lib/analytics/analytics.ts` used the old worker hostname and ingest prefix.

## Fix

The app points analytics at the renamed worker and its `/i/ph` path. `js/analytics-proxy/wrangler.jsonc` and `src/index.ts` define the corresponding worker name and forwarding route.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 2445
title: "fix(analytics): missing GA measurement id"
date: 2026-04-08
area: "analytics"
crates: []
paths:
  - "js/app/packages/service-clients/service-stripe/client.ts"
severity: user-facing
source: enriched
---

# fix(analytics): missing GA measurement id

[#2445](https://github.com/macro-inc/macro/pull/2445), merged 2026-04-08.

## Symptom

The checkout client lacked the analytics measurement ID used to look up the browser client ID.

## Root cause

`getGaClientId` in `service-stripe/client.ts` depended on `VITE_GA_MEASUREMENT_ID` being set.

## Fix

Use the configured measurement ID directly in the `gtag` call. Preserve the callback that resolves the client ID and clears its timeout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

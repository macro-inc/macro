---
pr: 7873
title: "Fix Grafana telemetry copies in the dev Worker runtime"
date: 2026-10-09
area: "unknown"
crates:
  - "analytics-proxy"
paths:
  - "services/analytics-proxy/src/index.ts"
severity: user-facing
source: enriched
---

# Fix Grafana telemetry copies in the dev Worker runtime

[#7873](https://github.com/macro-inc/macro/pull/7873), merged 2026-10-09.

## Symptom

The development analytics Worker failed to send the optional Grafana copy of browser
telemetry.

## Root cause

The deployed Worker rejected the request with `redirect: 'error'` before sending the
copy.

## Fix

`copyTelemetry` in `services/analytics-proxy/src/index.ts` uses manual redirect
handling. Redirects are left unfollowed and the existing non-success response handling
rejects them.

## How it was found

The failure was reproduced in the deployed development Worker.

## Prevention

No new regression test added.

## Prior art

None found.

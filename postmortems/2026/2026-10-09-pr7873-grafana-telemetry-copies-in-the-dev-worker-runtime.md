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
source: backfilled
---

# Fix Grafana telemetry copies in the dev Worker runtime

[#7873](https://github.com/macro-inc/macro/pull/7873), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The deployed dev Worker rejects `redirect: 'error'` before sending the optional Grafana copy, leaving browser telemetry absent from Ohio. Use `redirect: 'manual'`; redirects remain unfollowed and the existing non-success handling rejects their responses. The primary Datadog request is unchanged.

Validated with Worker type generation/typechecking, `just check`, and code, robustness, consistency, simplification, and scope reviews. The failure was reproduced in the deployed dev runtime; ingestion readback will be verified after deployment.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

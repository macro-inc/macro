---
pr: 12803
title: "fix(app-route): serve the app when the title lookup is slow"
date: 2026-12-02
area: "app-route"
crates: []
paths:
  - "infra/stacks/web-app/app-route.test.ts"
  - "infra/stacks/web-app/appRouteLambda/index.mjs"
severity: internal
source: enriched
---

# fix(app-route): serve the app when the title lookup is slow

[#12803](https://github.com/macro-inc/macro/pull/12803), merged 2026-12-02.

## Symptom

Opening an app URL directly could return a CloudFront 502 when title lookup was slow.

## Root cause

The route Lambda awaited document preview without a timeout of its own, so that optional lookup could exhaust the Lambda's time limit.

## Fix

`appRouteLambda/index.mjs` bounds the fetch at 2.5 seconds and serves the app with a fallback title. Booking routes skip lookup, and title insertion uses a replacement function.

## How it was found

_not recorded_

## Prevention

`infra/stacks/web-app/app-route.test.ts` adds route title handling coverage.

## Prior art

None found.

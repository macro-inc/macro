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
source: backfilled
---

# fix(app-route): serve the app when the title lookup is slow

[#12803](https://github.com/macro-inc/macro/pull/12803), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening an app URL directly runs the route Lambda, which waited with no limit for a page title from the document preview service; when that service is slow (on dev it has been waiting seconds for database connections) the Lambda hit its 3 s timeout and CloudFront showed a 502 page, on booking links and every other app route. The title fetch now gives up at 2.5 s and serves the app without a title, which leaves prod untouched: its slowest requests, cold starts, finish within 2.4 s. Booking routes skip the lookup, since their ids are not documents, and keep the "Macro - AI Workspace" title they get today.

Also included: the title is now inserted with a replacer function, so a document name containing `$'` or `$&` no longer pulls template text into the `<title>`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/web-app/app-route.test.ts`

## Prior art

_not recorded_

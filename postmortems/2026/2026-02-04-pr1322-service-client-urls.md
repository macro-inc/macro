---
pr: 1322
title: "fix(core): service client urls"
date: 2026-02-04
area: "core"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/client.ts"
  - "js/app/packages/service-clients/service-notification/client.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: enriched
---

# fix(core): service client urls

[#1322](https://github.com/macro-inc/macro/pull/1322), merged 2026-02-04.

## Symptom

The cognition, notification, and storage clients constructed request URLs with an extra
slash.

## Root cause

`dcsFetch`, `notificationFetch`, and `dssFetch` inserted a slash between the host and
the supplied path.

## Fix

`js/app/packages/service-clients/` changes each affected `client.ts` to concatenate the
host and path directly. The path already supplies its separator.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

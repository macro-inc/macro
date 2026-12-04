---
pr: 2125
title: "fix(analytics): use proxy for posthog"
date: 2026-03-23
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/posthog.tsx"
severity: user-facing
source: enriched
---

# fix(analytics): use proxy for posthog

[#2125](https://github.com/macro-inc/macro/pull/2125), merged 2026-03-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`PosthogProvider` in `app/lib/analytics/posthog.tsx` now configures `api_host` with the analytics proxy ingestion endpoint. The client sends ingestion requests through the proxy.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

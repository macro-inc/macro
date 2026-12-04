---
pr: 5139
title: "fix(analytics): posthog recorder script blocked, no session recordings sometimes"
date: 2026-07-23
area: "analytics"
crates:
  - "analytics-proxy"
  - "web"
paths:
  - "apps/web/src/lib/analytics/analytics.ts"
  - "services/analytics-proxy/src/index.ts"
severity: user-facing
source: enriched
---

# fix(analytics): posthog recorder script blocked, no session recordings sometimes

[#5139](https://github.com/macro-inc/macro/pull/5139), merged 2026-07-23.

## Symptom

When the analytics recorder script was blocked, session recording did not start.

## Root cause

The analytics SDK requested its default recorder asset name.

## Fix

Rewrite that script request to the `runtime.js` proxy alias in `analytics.ts`. Resolve the alias to the recorder asset in `services/analytics-proxy/src/index.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

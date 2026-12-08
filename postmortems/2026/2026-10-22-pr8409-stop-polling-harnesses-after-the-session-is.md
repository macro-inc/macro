---
pr: 8409
title: "fix(harnesses): stop polling harnesses after the session is rejected"
date: 2026-10-22
area: "harnesses"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/harnesses/harnesses.test.tsx"
  - "apps/web/src/lib/queries/harnesses/harnesses.ts"
severity: user-facing
source: enriched
---

# fix(harnesses): stop polling harnesses after the session is rejected

[#8409](https://github.com/macro-inc/macro/pull/8409), merged 2026-10-22.

## Symptom

A signed-out tab could keep sending harness-list requests that returned HTTP 401 every 15 seconds.

## Root cause

In `queries/harnesses/harnesses.ts`, the query's fixed polling interval ran independently of the unauthorized retry policy.

## Fix

The interval returns false when the latest query error is unauthorized. It remains 15 seconds for other outcomes.

## How it was found

Production traces identified a persistent 15-second pattern of unauthorized requests from a long-lived tab.

## Prevention

`queries/harnesses/harnesses.test.tsx` covers stopping on unauthorized and continuing for other errors.

## Prior art

None found.

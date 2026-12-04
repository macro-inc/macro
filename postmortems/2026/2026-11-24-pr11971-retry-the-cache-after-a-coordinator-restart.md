---
pr: 11971
title: "fix(graphql-cache): retry the cache after a coordinator restart"
date: 2026-11-24
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(graphql-cache): retry the cache after a coordinator restart

[#11971](https://github.com/macro-inc/macro/pull/11971), merged 2026-11-24.

## Symptom

A cache coordinator restart could leave the cache disabled for the page session and email drafts queued until a reload.

## Root cause

The worker transport restart surfaced as an untyped or terminal recovery failure even though storage was untouched.

## Fix

Classify the coordinator restart as retryable and recover the existing scope without replaying uncertain writes. Keep draft sync gated until the replacement queue is readable.

## How it was found

Production telemetry recorded failed cache initialization and recovery stopping on transport restarts.

## Prevention

Cover restart and recovery in `worker-host.integration.test.ts`, `cache-recovery.test.ts`, and `graphql-soup.test.ts`.

## Prior art

- [#10888](https://github.com/macro-inc/macro/pull/10888): set the boundary on retries for cache failures that cannot recover.

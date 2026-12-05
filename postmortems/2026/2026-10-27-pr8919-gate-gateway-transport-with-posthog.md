---
pr: 8919
title: "fix(sync): gate gateway transport with PostHog"
date: 2026-10-27
area: "sync"
crates:
  - "sync-router"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/service-clients/service-sync/source/helpers.test.ts"
  - "apps/web/src/lib/service-clients/service-sync/source/helpers.ts"
  - "docs/agent-guide/documents.md"
  - "services/sync-router/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(sync): gate gateway transport with PostHog

[#8919](https://github.com/macro-inc/macro/pull/8919), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Gateway sync defaulted on without a hosted sync router provisioned in the repository.

## Fix

Deployed clients use the `sync-via-gateway` flag when creating each document sync
source. They choose direct sync when the flag is disabled or unknown, with the existing
environment setting available for explicit override.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

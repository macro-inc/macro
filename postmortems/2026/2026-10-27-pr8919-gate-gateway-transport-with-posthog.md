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
source: backfilled
---

# fix(sync): gate gateway transport with PostHog

[#8919](https://github.com/macro-inc/macro/pull/8919), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Gateway sync was enabled unconditionally by default even though the sync router has no hosted deployment in this repository. Rollout needs to stay on direct sync until the gateway path is provisioned and explicitly enabled.

## Fix

- Replace the environment-only switch with PostHog flag `sync-via-gateway` in deployed dev and production, retaining `VITE_SYNC_VIA_GATEWAY` as an explicit override.
- Read the flag when each document sync source is created. Disabled or unknown values use direct sync; an existing source keeps its transport until it is recreated. PostHog can initially serve a cached value, so rollout changes apply to sources created after the client receives the updated flag.
- Document router provisioning, local overrides, and recreating sessions after rollout updates arrive.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-sync/source/helpers.test.ts`

## Prior art

_not recorded_

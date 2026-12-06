---
pr: 12100
title: "fix(calendar): land a create that settled while the cache was paused"
date: 2026-11-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): land a create that settled while the cache was paused

[#12100](https://github.com/macro-inc/macro/pull/12100), merged 2026-11-25.

## Symptom

A calendar create that settled while the local cache was paused could leave later edits using a temporary ID.

## Root cause

In `calendar/graphql/mutations.ts`, a refused cache read was treated as a completed lookup with no server ID.

## Fix

Keep confirmed creates pending until a cache host can read their server IDs. Retry on readiness, host replacement, or a pending edit, and ignore duplicate or stale completions.

## How it was found

_not recorded_

## Prevention

Add paused settlement cases in `calendar/graphql/tests/mutations.test.ts` and readiness coverage in `graphql-cache/host/worker-host.test.ts`.

## Prior art

- [#12023](https://github.com/macro-inc/macro/pull/12023): Introduced paused cache handling.
- [#12053](https://github.com/macro-inc/macro/pull/12053): Allowed calendar creates to settle after their dialogs closed.

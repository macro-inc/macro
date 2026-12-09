---
pr: 8668
title: "fix(home): stop sending a nil uuid as the channel thread participant"
date: 2026-10-23
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/queries/home-query.ts"
  - "apps/web/src/features/home/queries/home-results.test.ts"
  - "apps/web/src/features/home/queries/home-search.test.ts"
  - "apps/web/src/features/home/queries/home-search.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-query.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.ts"
severity: user-facing
source: enriched
---

# fix(home): stop sending a nil uuid as the channel thread participant

[#8668](https://github.com/macro-inc/macro/pull/8668), merged 2026-10-23.

## Symptom

A cold app load sent a Home Signal request that returned HTTP 422 before user info finished loading.

## Root cause

`home-query.ts` fell back to a nil UUID for `channelThreadParticipantId`, which the API parses as a Macro user ID.

## Fix

Home query hooks wait for the viewer ID, and `home-query.ts` uses a match-none thread ID when it has no viewer. `home-search.ts` adds participant filters only once a real user ID is available.

## How it was found

Cold-load traces showed a 422 on the placeholder followed by a successful request with the resolved user ID.

## Prevention

`apps/web/src/features/home/queries/home-results.test.ts`, `home-search.test.ts`, `use-home-query.test.ts`, and `use-home-unread-query.test.ts` cover request filters and viewer readiness.

## Prior art

None found.

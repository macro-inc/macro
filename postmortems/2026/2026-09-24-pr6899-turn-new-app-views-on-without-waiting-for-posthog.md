---
pr: 6899
title: "fix(web): turn new app views on without waiting for PostHog"
date: 2026-09-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/core/tests/featureFlags.test.ts"
severity: user-facing
source: enriched
---

# fix(web): turn new app views on without waiting for PostHog

[#6899](https://github.com/macro-inc/macro/pull/6899), merged 2026-09-24.

## Symptom

Production could show the old app shell on first paint and switch the sidebar and views mid-load.

## Root cause

`enableNewAppViews` had a development-only default and waited for the analytics provider in production.

## Fix

`featureFlags.ts` defaults the flag to `true` in every environment. The first render can use the new views without waiting, and the local environment override still works.

## How it was found

The PR records that the production flash remained after #6897.

## Prevention

`apps/web/src/lib/core/tests/featureFlags.test.ts` verifies the production default without a provider call and the override to disable it.

## Prior art

- [#6897](https://github.com/macro-inc/macro/pull/6897): Preceded this follow-up for the production load flash.

---
pr: 7027
title: "fix(web): start feature flags from PostHog's cache"
date: 2026-09-26
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/posthog.test.tsx"
  - "apps/web/src/lib/analytics/posthog.tsx"
severity: user-facing
source: enriched
---

# fix(web): start feature flags from PostHog's cache

[#7027](https://github.com/macro-inc/macro/pull/7027), merged 2026-09-26.

## Symptom

The email list briefly returned to its loading spinner shortly after opening.

## Root cause

`PosthogProvider` initialized with flags off until the network callback. When the GraphQL soup flag arrived, the active list query switched from REST to GraphQL.

## Fix

Seed provider state from `posthog.featureFlags.getFlags()` in `posthog.tsx` and treat a cached snapshot as loaded. Keep applying the later network result.

## How it was found

_not recorded_

## Prevention

`posthog.test.tsx` checks that cached flags are served before the network callback and updated afterward.

## Prior art

None found.

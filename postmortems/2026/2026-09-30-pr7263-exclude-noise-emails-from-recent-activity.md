---
pr: 7263
title: "fix(home): exclude noise emails from recent activity"
date: 2026-09-30
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/features/home/queries/home-results.test.ts"
  - "apps/web/src/features/home/queries/home-results.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.test.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(home): exclude noise emails from recent activity

[#7263](https://github.com/macro-inc/macro/pull/7263), merged 2026-09-30.

## Symptom

Recently touched Noise or unclassified emails appeared in desktop Home despite the Signal inbox filter.

## Root cause

In `features/home/queries/home-results.ts`, the shared merge admitted unfiltered recent email activity.

## Fix

Allow recent email into `mergeHomeEntities` only when `isSignal === true`. Expose the wire field on `EmailEntity` and preserve pagination across Noise-only pages.

## How it was found

Regression cases reproduced Noise messages, Noise drafts, and unclassified email appearing in Home.

## Prevention

Add coverage in `home-results.test.ts`, `use-home-query.test.ts`, and `lib/queries/soup/transform-utils.test.ts`.

## Prior art

- [#6419](https://github.com/macro-inc/macro/pull/6419): Introduced the unfiltered activity merge.

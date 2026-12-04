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
source: backfilled
---

# fix(web): start feature flags from PostHog's cache

[#7027](https://github.com/macro-inc/macro/pull/7027), merged 2026-09-26.

## Symptom

A second or two after the email view opens, the list drops to its spinner and rebuilds.

`PosthogProvider` marks flags loaded only when `onFeatureFlags` fires. posthog-js fires that only after its network `/flags` response, even for returning users whose flags are cached in localStorage. Until then every remote flag reads `false`. When the answer lands, the flags flip together. `enableGraphqlSoup` has no default, so soup queries start on REST and switch to GraphQL mid-load. The email list treats the new query as pending, clears its rows and shows the spinner again. Other flag-gated UI also swaps after first paint.

## Root cause

_not recorded_

## Fix

Seed the provider from `posthog.featureFlags.getFlags()`, the snapshot PostHog cached on the previous visit. When a cached snapshot exists, `flagsLoaded` starts `true`. `getFeatureFlagResult` already serves cached values before `/flags` answers. The network answer still arrives through `onFeatureFlags` and updates any flag whose value changed. First-ever visits have no cache and keep the current behaviour.

## How it was found

_not recorded_

## Prevention

- New unit test: cached flags are served before PostHog answers and the answer still applies. It fails on `main`.
- Browser, with PostHog temporarily enabled in a local dev build (not committed) and `/i/ph/flags` held for 3s:
  - `main`: rows render over REST at 4.1s, then the spinner returns at 7.0s and the rows remount from GraphQL.
  - This branch: rows render once at 4.5s and stay; no second spinner.
- `just check` passes.

## Prior art

_not recorded_

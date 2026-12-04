---
pr: 6678
title: "fix(activity): preserve live entity preview subscriptions"
date: 2026-09-21
area: "activity"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.test.tsx"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(activity): preserve live entity preview subscriptions

[#6678](https://github.com/macro-inc/macro/pull/6678), merged 2026-09-21.

## Symptom

Opening Activity with GraphQL previews enabled could freeze the page.

## Root cause

`usePropertyEntityDisplay.tsx` read reactive preview values inside the logic that owned preview subscriptions. Updates could repeatedly recreate subscriptions and rebatch synchronously.

## Fix

`usePropertyEntityDisplay` memoizes subscription sources separately from reading their reactive values. It also untracks fallback query setup so preview results do not cause the owning memo to resubscribe.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/hooks/usePropertyEntityDisplay.test.tsx` exercises the real preview batcher with a disabled TanStack fallback and bounds the regression failure so the test cannot hang.

## Prior art

None found.

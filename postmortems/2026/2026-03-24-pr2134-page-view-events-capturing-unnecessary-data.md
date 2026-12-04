---
pr: 2134
title: "fix(analytics): page view events capturing unnecessary data"
date: 2026-03-24
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
  - "js/app/packages/app/lib/analytics/analytics.ts"
  - "js/app/packages/app/lib/analytics/app-events.ts"
  - "js/app/packages/app/lib/analytics/providers.ts"
  - "js/app/packages/core/internal/BlockLoader.tsx"
severity: user-facing
source: backfilled
---

# fix(analytics): page view events capturing unnecessary data

[#2134](https://github.com/macro-inc/macro/pull/2134), merged 2026-03-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR changes the way page view events are captured. 

Currently, the page view event is auto captured by the analytics providers but this causes each event to capture the DOM document title which contains data like document, channel, email, etc. names/titles. Besides this data being largely irrelevant because there can be an infinite amount of dynamic pages due to user generated content, this data can also be sensitive and should not be captured.

In this PR, the automatic page view event tracking is replaced with manual page view tracking for component and blocks

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

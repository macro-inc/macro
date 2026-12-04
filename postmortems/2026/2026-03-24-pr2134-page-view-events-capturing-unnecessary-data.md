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
source: enriched
---

# fix(analytics): page view events capturing unnecessary data

[#2134](https://github.com/macro-inc/macro/pull/2134), merged 2026-03-24.

## Symptom

Analytics page views included user-generated document, channel, and email titles.

## Root cause

The analytics providers automatically recorded page views using the DOM document title, which could contain the open item's name.

## Fix

`providers.ts` disables automatic page-view behavior, and `analytics.ts` adds `pageView` with an explicit title parameter. Login, signup, and the registered split views send fixed titles when they mount.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

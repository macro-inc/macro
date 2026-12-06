---
pr: 6897
title: "fix(web): stop the production load flash when PostHog flags arrive"
date: 2026-09-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/posthog.test.tsx"
  - "apps/web/src/lib/analytics/posthog.tsx"
severity: user-facing
source: enriched
---

# fix(web): stop the production load flash when PostHog flags arrive

[#6897](https://github.com/macro-inc/macro/pull/6897), merged 2026-09-24.

## Symptom

On production startup, the main panel could briefly return to the loading logo after it had already painted.

## Root cause

A post-paint feature flag update mounted a lazy view with an unloaded chunk, triggering the panel's suspense fallback.

## Fix

Wrap flag updates in `startTransition` in `apps/web/src/lib/analytics/posthog.tsx`. An already rendered panel stays visible until the replacement view is ready.

## How it was found

A local reproduction delayed flag delivery and recorded the loading fallback in the DOM timeline.

## Prevention

Add transition behavior coverage in `apps/web/src/lib/analytics/posthog.test.tsx`.

## Prior art

- [#6728](https://github.com/macro-inc/macro/pull/6728): moved the flagged panels to lazy route imports.
- [#6815](https://github.com/macro-inc/macro/pull/6815): added the loading fallback surfaced by that suspension.

---
pr: 11451
title: "fix(web): read flags off, not loading, where PostHog never starts"
date: 2026-11-19
area: "web"
crates:
  - "web"
paths:
  - ".agents/skills/feature-flags/SKILL.md"
  - "apps/web/src/lib/analytics/posthog.test.tsx"
  - "apps/web/src/lib/analytics/posthog.tsx"
severity: user-facing
source: backfilled
---

# fix(web): read flags off, not loading, where PostHog never starts

[#11451](https://github.com/macro-inc/macro/pull/11451), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

The CRM email privacy settings (#11417) wait for the
`enable-crm-selective-email-contribution` flag before choosing what to
show. A build that never starts PostHog never gets a flag answer: the Vite
dev server (analytics is off there), and bundles built without
`VITE_POSTHOG_API_KEY`, such as local stack and email e2e bundles. There
`useFeatureFlag` stayed `{ loading: true }` for good, so Settings → CRM
stayed on "Loading email settings…" and never showed the domain
blocklists, although the flag's comment says it is off in dev and local.

The full-stack e2e test "an excluded domain keeps its mail out of the CRM"
has failed on it since #11417, on both providers: the page loads its
policy (200, mode `all`) and makes no PostHog request.

Deployed builds start PostHog and are not affected: a blocked or failed
flag request already ends as flags-off (`errorsLoading`).

## Fix

- `posthog.tsx`: when PostHog was never started (`posthog.__loaded` is
  false; `createAnalytics` runs `init` synchronously at module load, before
  any provider mounts), the provider starts where an unreachable PostHog
  ends up: flags loaded, none on, marked unreachable. Every other gate on
  `loading` or `flagsLoaded` then takes its off path in those builds instead
  of waiting forever.
- `posthog.test.tsx`: flags read off, not loading, in a build that never
  started PostHog; `enabledWhenUnreachable` reads on there.
- `feature-flags` skill: says what such a build answers.

A narrower fix, pinning the flag off in the e2e build recipe, would leave
the page stuck for anyone running the app locally.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/analytics/posthog.test.tsx`

## Prior art

_not recorded_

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
source: enriched
---

# fix(web): read flags off, not loading, where PostHog never starts

[#11451](https://github.com/macro-inc/macro/pull/11451), merged 2026-11-19.

## Symptom

Local CRM Settings could stay on Loading email settings indefinitely.

## Root cause

`useFeatureFlag` stayed pending in builds where PostHog was never initialized.

## Fix

`posthog.tsx` resolves flags as off in builds that never start analytics. The CRM view can then render its default settings.

## How it was found

The full-stack email privacy test failed on both providers without a PostHog request.

## Prevention

`posthog.test.tsx` covers flag resolution when analytics does not start.

## Prior art

- [#11417](https://github.com/macro-inc/macro/pull/11417): Added the flag-dependent CRM email privacy UI.

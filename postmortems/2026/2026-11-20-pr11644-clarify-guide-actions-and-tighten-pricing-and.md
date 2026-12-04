---
pr: 11644
title: "fix(marketing): clarify guide actions and tighten pricing and video layouts"
date: 2026-11-20
area: "marketing"
crates:
  - "docs"
  - "marketing"
paths:
  - "apps/docs/switch-to-macro.mdx"
  - "apps/marketing/src/app/routes/RoutePricing.css"
  - "apps/marketing/src/app/routes/RoutePricing.tsx"
  - "apps/marketing/src/features/documentation/views/DocumentationPage.tsx"
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.test.tsx"
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.tsx"
  - "apps/marketing/src/features/marketing/components/TutorialVideoEmbed.test.tsx"
  - "apps/marketing/src/features/marketing/components/TutorialVideoEmbed.tsx"
severity: user-facing
source: backfilled
---

# fix(marketing): clarify guide actions and tighten pricing and video layouts

[#11644](https://github.com/macro-inc/macro/pull/11644), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Standardize the watch buttons across all five main benefits, simplify the switching guide and Support footer, and place the open-source note below the plan comparison.

TypeScript, SEO, docs redirects, and generated-page checks passed. The local environment blocked browser verification.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/marketing/components/DemoBookingDialog.test.tsx`
- `apps/marketing/src/features/marketing/components/TutorialVideoEmbed.test.tsx`

## Prior art

_not recorded_

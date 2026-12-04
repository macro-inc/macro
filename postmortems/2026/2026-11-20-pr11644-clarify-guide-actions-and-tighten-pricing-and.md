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
source: enriched
---

# fix(marketing): clarify guide actions and tighten pricing and video layouts

[#11644](https://github.com/macro-inc/macro/pull/11644), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Standardize video actions and shorten the switching guidance in `switch-to-macro.mdx`. Simplify the documentation footer and move the open-source note below the comparison in `RoutePricing.tsx`.

## How it was found

_not recorded_

## Prevention

Update `apps/marketing/src/features/marketing/components/DemoBookingDialog.test.tsx` and `TutorialVideoEmbed.test.tsx` for the changed actions.

## Prior art

None found.

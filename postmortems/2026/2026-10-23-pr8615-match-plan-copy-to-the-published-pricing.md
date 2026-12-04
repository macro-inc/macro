---
pr: 8615
title: "fix(onboarding): match plan copy to the published pricing"
date: 2026-10-23
area: "onboarding"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/features/setup/components/PlanComparison.tsx"
  - "apps/marketing/src/features/setup/components/PlanSelection.tsx"
  - "apps/marketing/src/features/setup/core/planComparison.ts"
  - "apps/web/src/features/onboarding/core/plan-comparison.ts"
  - "apps/web/src/features/onboarding/views/plan-step.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): match plan copy to the published pricing

[#8615](https://github.com/macro-inc/macro/pull/8615), merged 2026-10-23.

## Symptom

Onboarding advertised 1 TB for Pro and Haiku for the free tier, which differed from the published pricing.

## Root cause

The onboarding plan comparison and offer text retained outdated storage and model values.

## Fix

The web onboarding and `apps/marketing/src/features/setup` plan components show 100 GB for Pro and Gemini Flash for the free tier. The web comparison retains 1 TB for Max.

## How it was found

The PR compared onboarding copy with the pricing page, billing table, and plan catalog.

## Prevention

No new regression test added.

## Prior art

None found.

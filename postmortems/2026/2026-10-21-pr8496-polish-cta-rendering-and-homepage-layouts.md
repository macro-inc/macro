---
pr: 8496
title: "fix(marketing): polish CTA rendering and homepage layouts"
date: 2026-10-21
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/verifyProductPages.ts"
  - "apps/marketing/src/app/components/sections/ComparisonTable.tsx"
  - "apps/marketing/src/app/routes/RouteMigrate.tsx"
  - "apps/marketing/src/features/marketing/components/HomepagePullRequest.tsx"
  - "apps/marketing/src/features/marketing/components/HomepageSpreadsheet.tsx"
  - "apps/marketing/src/features/marketing/components/animateHomepageCta.ts"
  - "apps/marketing/src/features/marketing/components/comparisons/FeatureComparisons.tsx"
  - "apps/marketing/src/features/marketing/components/comparisons/MigrationComparison.test.tsx"
  - "apps/marketing/src/features/marketing/components/comparisons/feature-comparisons.css"
  - "apps/marketing/src/features/marketing/components/demo-agent-chip.css"
  - "apps/marketing/src/features/marketing/components/email/email-hero.css"
  - "apps/marketing/src/features/marketing/components/homepage-agent-trace.css"
  - "apps/marketing/src/features/marketing/components/homepage-crm.css"
  - "apps/marketing/src/features/marketing/components/site-navigation.css"
  - "apps/marketing/src/features/marketing/components/workspace-story.css"
  - "apps/marketing/src/features/marketing/core/migration-comparisons.ts"
  - "apps/marketing/src/features/setup/cream-preview.css"
severity: user-facing
source: enriched
---

# fix(marketing): polish CTA rendering and homepage layouts

[#8496](https://github.com/macro-inc/macro/pull/8496), merged 2026-10-21.

## Symptom

Safari could wrap the homepage hero description earlier than intended, the settled footer CTA could look blurry, and some homepage components used inconsistent spacing.

## Root cause

Hero descriptions shrink-wrapped, and the settled CTA retained scaling. Some demo and comparison sections used their own wrappers and spacing.

## Fix

Stabilize hero width and render the settled CTA at native size. Match action-pill sizing, simplify the spreadsheet and CRM demo styling, and align the migration overview with product comparisons.

## How it was found

_not recorded_

## Prevention

Updated `comparisons/MigrationComparison.test.tsx`.

## Prior art

None found.

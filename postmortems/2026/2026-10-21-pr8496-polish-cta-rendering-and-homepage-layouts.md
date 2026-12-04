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
source: backfilled
---

# fix(marketing): polish CTA rendering and homepage layouts

[#8496](https://github.com/macro-inc/macro/pull/8496), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Several small marketing UI inconsistencies remained: mismatched agent action buttons, Safari hero text wrapping, blurry scaled footer text, extra spreadsheet chrome and spacing, and a migration overview that differed from the product comparison tables.

## Fix

- Match Merge/Merged and Open session pill dimensions and touch sizing.
- Give hero descriptions a stable width and render the settled Open app CTA at native resolution while preserving its animation.
- Remove the spreadsheet status bar and redundant bottom spacer, and remove the landing CRM illustration’s decorative outer backdrop while retaining its native window.
- Reuse the framed product comparison table on Migration, with contained horizontal scrolling and explained partial support.
- Add regression coverage for hero wrapping, footer rendering/reset, and migration comparison behavior; update website guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/marketing/components/comparisons/MigrationComparison.test.tsx`

## Prior art

_not recorded_

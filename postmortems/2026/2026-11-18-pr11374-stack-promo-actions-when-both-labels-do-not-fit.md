---
pr: 11374
title: "fix(sidebar-promotion): stack promo actions when both labels do not fit"
date: 2026-11-18
area: "sidebar-promotion"
crates:
  - "web"
paths:
  - "apps/web/src/features/sidebar-promotion/browser-test/promotions.browser.e2e.ts"
  - "apps/web/src/features/sidebar-promotion/browser-test/promotions.tsx"
  - "apps/web/src/features/sidebar-promotion/components/promo-card.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar-promotion): stack promo actions when both labels do not fit

[#11374](https://github.com/macro-inc/macro/pull/11374), merged 2026-11-18.

## Symptom

Connect tools and Invite team could spill out of their buttons in the Home sidebar setup card.

## Root cause

The flex row let buttons shrink below their nonwrapping labels.

## Fix

Enable wrapping in `promo-card.tsx` and remove the zero minimum width. Actions share a row when they fit and stack when they need more space.

## How it was found

The sidebar fixture reproduced overflow at narrow widths with the app font loaded.

## Prevention

`promotions.browser.e2e.ts` checks action label bounds at narrow widths.

## Prior art

None found.

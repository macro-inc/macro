---
pr: 8523
title: "fix(marketing): style product pages before their first paint"
date: 2026-10-22
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/prerender.ts"
  - "apps/marketing/scripts/verifyProductPages.ts"
  - "apps/marketing/src/features/marketing/components/product/ProductPage.tsx"
severity: user-facing
source: enriched
---

# fix(marketing): style product pages before their first paint

[#8523](https://github.com/macro-inc/macro/pull/8523), merged 2026-10-22.

## Symptom

Cold navigation to six product pages briefly showed a full-screen logo before JavaScript loaded.

## Root cause

`scripts/prerender.ts` mapped routes to entries that did not match their lazy modules, so their prerendered HTML lacked route styles. The logo lacked explicit dimensions.

## Fix

The mapping follows the lazy route modules and resolves generated entry names, failing on missing or ambiguous assets. `ProductPage.tsx` sets intrinsic 20-pixel logo dimensions.

## How it was found

_not recorded_

## Prevention

`apps/marketing/scripts/verifyProductPages.ts` checks styled first paint across all eight product pages while holding scripts.

## Prior art

None found.

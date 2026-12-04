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
source: backfilled
---

# fix(marketing): style product pages before their first paint

[#8523](https://github.com/macro-inc/macro/pull/8523), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Cold navigation to six product pages briefly displayed a full-screen Macro logo because their prerendered HTML omitted the route styles. JavaScript eventually repaired the page, hiding the underlying first-paint problem.

## Fix

- Match prerender asset mappings to the actual lazy route modules and resolve CRM's generated Vite entry.
- Fail the build for missing or ambiguous route assets.
- Give product logos explicit 20px dimensions.
- Check all eight product pages with scripts held before allowing JavaScript to load, and document the first-paint requirement.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 8437
title: "fix(marketing): smooth page loads and simplify mobile navigation"
date: 2026-10-21
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/app/main/App.tsx"
  - "apps/marketing/src/app/main/index.test.tsx"
  - "apps/marketing/src/app/main/index.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.test.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.tsx"
  - "apps/marketing/src/features/marketing/components/site-navigation.css"
  - "apps/marketing/src/features/setup/cream-preview.css"
  - "docs/agent-guide/README.md"
severity: user-facing
source: backfilled
---

# fix(marketing): smooth page loads and simplify mobile navigation

[#8437](https://github.com/macro-inc/macro/pull/8437), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Cold visits to product pages briefly replaced page content with only the header while the lazy route loaded. Mobile navigation also showed an unnecessary second caret control, and light hero backgrounds lacked definition.

## Fix

- Load the requested product route and its styles before replacing prerendered content, with a delayed-load regression test.
- Use one mobile hamburger to open navigation, retain keyboard focus behavior, and keep the logo morph on desktop only.
- Reuse the hero wallpaper in warm stone tones with a softer light-theme shadow.
- Update the navigation and browser verification documentation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/app/main/index.test.tsx`
- `apps/marketing/src/features/marketing/components/SiteHeader.test.tsx`

## Prior art

_not recorded_

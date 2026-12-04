---
pr: 8457
title: "fix(marketing): prevent desktop demo flashing on mobile startup"
date: 2026-10-21
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/features/marketing/components/HomepageOpenSource.tsx"
  - "apps/marketing/src/features/marketing/components/homepage-open-source.css"
severity: user-facing
source: enriched
---

# fix(marketing): prevent desktop demo flashing on mobile startup

[#8457](https://github.com/macro-inc/macro/pull/8457), merged 2026-10-21.

## Symptom

On phones, the prerendered homepage briefly showed the desktop inbox demo before hydration.

## Root cause

The 800-pixel layout decision only took effect in JavaScript, so the desktop fallback could paint first.

## Fix

Apply the same breakpoint to the prerendered desktop demo in `homepage-open-source.css`. Hydration still switches to the mobile story.

## How it was found

_not recorded_

## Prevention

`apps/marketing/scripts/verifyHomepage.ts` checks phone-width demo visibility before and after hydration.

## Prior art

None found.

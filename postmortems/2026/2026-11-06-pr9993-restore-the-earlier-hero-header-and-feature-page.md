---
pr: 9993
title: "fix(website): restore the earlier hero, header and feature-page buttons"
date: 2026-11-06
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/verifyProductPages.ts"
  - "apps/marketing/src/features/marketing/components/HomepageScrollCue.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.tsx"
  - "apps/marketing/src/features/marketing/components/animateHomepageCta.ts"
  - "apps/marketing/src/features/marketing/components/feature-page.css"
  - "apps/marketing/src/features/marketing/components/homepage-scroll-cue.css"
  - "apps/marketing/src/features/marketing/components/site-navigation.css"
  - "apps/marketing/src/features/setup/Homepage.tsx"
  - "apps/marketing/src/features/setup/cream-preview.css"
severity: user-facing
source: enriched
---

# fix(website): restore the earlier hero, header and feature-page buttons

[#9993](https://github.com/macro-inc/macro/pull/9993), merged 2026-11-06.

## Symptom

The public site lost the earlier call-to-action styling and the homepage scroll cue's Explore label.

## Root cause

_not recorded_

## Fix

Restore the raised primary and quieter secondary treatments in `site-navigation.css` and the shared cream rules. Restore the Explore cue and apply the shared finish to the feature-page calls to action.

## How it was found

_not recorded_

## Prevention

Update `apps/marketing/scripts/verifyProductPages.ts` for feature-page presentation.

## Prior art

- [#8396](https://github.com/macro-inc/macro/pull/8396): It introduced the call-to-action restyling being reverted.

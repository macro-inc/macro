---
pr: 8147
title: "fix(marketing): style sample workspace before client scripts load"
date: 2026-10-16
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/verifyDemo.ts"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/features/setup/cream-preview.css"
  - "apps/marketing/vite.prerender.config.ts"
severity: user-facing
source: enriched
---

# fix(marketing): style sample workspace before client scripts load

[#8147](https://github.com/macro-inc/macro/pull/8147), merged 2026-10-16.

## Symptom

Safari could leave the homepage sample workspace displaying its prerendered view with unstyled controls, oversized avatars, and broken navigation.

## Root cause

The marketing prerender build skipped Tailwind, and the demo's cream styles relied on palette state set by client route code.

## Fix

The marketing build compiles the frozen utilities in the prerender as well as the client build. `cream-preview.css` reads the palette already set on the HTML element.

## How it was found

_not recorded_

## Prevention

`apps/marketing/scripts/verifyDemo.ts` adds responsive checks with client scripts blocked. `apps/marketing/scripts/verifyHomepage.ts` exercises the homepage iframe and carousel.

## Prior art

- [#8105](https://github.com/macro-inc/macro/pull/8105): Earlier fix for the sample workspace's Safari iframe startup.

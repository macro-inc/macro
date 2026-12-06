---
pr: 8949
title: "fix(marketing): keep homepage social headline clear of X's label"
date: 2026-10-27
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/index.html"
  - "apps/marketing/public/og/home-unified-2026-10-27.mp4"
  - "apps/marketing/public/og/home-unified-2026-10-27.png"
  - "apps/marketing/src/app/utils/utilSeo.test.ts"
  - "apps/marketing/src/app/utils/utilSeo.ts"
severity: user-facing
source: enriched
---

# fix(marketing): keep homepage social headline clear of X's label

[#8949](https://github.com/macro-inc/macro/pull/8949), merged 2026-10-27.

## Symptom

The homepage social preview headline overlapped the title label on X.

## Root cause

The headline and orbit extended into the lower part of the Open Graph image where X overlays its title.

## Fix

The new image and video assets move the headline upward and scale down the orbit. `apps/marketing/index.html` and `utilSeo.ts` reference the versioned assets.

## How it was found

_not recorded_

## Prevention

`apps/marketing/src/app/utils/utilSeo.test.ts` checks the updated preview asset URLs.

## Prior art

- [#7374](https://github.com/macro-inc/macro/pull/7374): Earlier replacement of the homepage social preview image.

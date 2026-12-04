---
pr: 7374
title: "fix(marketing): replace outdated homepage social preview image"
date: 2026-10-05
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/index.html"
  - "apps/marketing/public/og/home-2026-10.png"
  - "apps/marketing/src/app/utils/utilSeo.ts"
severity: user-facing
source: backfilled
---

# fix(marketing): replace outdated homepage social preview image

[#7374](https://github.com/macro-inc/macro/pull/7374), merged 2026-10-05.

## Symptom

Links to macro.com unfurl with a screenshot of the **old** homepage ("The unified system for work.", old nav). Every page without its own image falls back to `DEFAULT_OG_IMAGE` → `/og-image.jpg`, and that file is the old screenshot.

## Root cause

_not recorded_

## Fix

- New image `apps/marketing/public/og/home-2026-10.png`: a capture of the current landing page at 2400×1260 (1.91:1, the 1200×630 Open Graph size at 2x), 236 KB. That's under WhatsApp's ~300 KB preview limit.
- `DEFAULT_OG_IMAGE` (`utilSeo.ts`) and the `index.html` default point to it. The new filename means CloudFront and social platform caches can't keep serving the old image.
- `og-image.jpg` is kept, because the Organization JSON-LD still uses it as `logo`.

| Before | After |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

- `bun scripts/verify-seo.ts` passes. It checks that the `og:image` file exists in `dist/` for every route.
- Built `dist/index.html` and `dist/pricing/index.html` emit `og:image = https://macro.com/og/home-2026-10.png`.
- `verifyHomepage` couldn't run locally because the Playwright headless browser isn't installed. That's unrelated to this change.

## Prior art

_not recorded_

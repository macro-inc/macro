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
source: backfilled
---

# fix(marketing): keep homepage social headline clear of X's label

[#8949](https://github.com/macro-inc/macro/pull/8949), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

X puts its title label over the bottom of large image cards. On the homepage preview, that label covered the second line of the headline ("for your company.").

## Fix

- Re-render the homepage Open Graph image (2400×1260) and the 18-second video (1200×630, 60fps). The orbit is scaled to 78% and the headline moves up by about 15% of the card height, so the bottom quarter stays clear. The video gets the same change, so its first frame still matches the image.
- Publish both under new versioned URLs (`og/home-unified-2026-10-27.{png,mp4}`) in `index.html` and `utilSeo.ts`, with the test updated to match. The earlier files are kept for cached previews. The MP4 is stored in LFS like the previous one.
- Add a note to `apps/marketing/README.md` to keep the headline out of the label area.

| Before | After |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/app/utils/utilSeo.test.ts`

## Prior art

_not recorded_

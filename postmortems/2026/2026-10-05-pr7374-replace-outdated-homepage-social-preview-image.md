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
source: enriched
---

# fix(marketing): replace outdated homepage social preview image

[#7374](https://github.com/macro-inc/macro/pull/7374), merged 2026-10-05.

## Symptom

Shared homepage links showed a preview of the old landing page.

## Root cause

`DEFAULT_OG_IMAGE` in `utilSeo.ts` and the fallback Open Graph tag in `index.html` referenced the old screenshot.

## Fix

Both metadata paths now reference `apps/marketing/public/og/home-2026-10.png`. The new path lets preview consumers request the current screenshot separately from the old cached file.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

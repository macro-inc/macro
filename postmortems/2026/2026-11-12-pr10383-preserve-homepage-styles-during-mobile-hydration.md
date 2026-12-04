---
pr: 10383
title: "fix(marketing): preserve homepage styles during mobile hydration"
date: 2026-11-12
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/prerender.ts"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/features/setup/Homepage.tsx"
severity: user-facing
source: backfilled
---

# fix(marketing): preserve homepage styles during mobile hydration

[#10383](https://github.com/macro-inc/macro/pull/10383), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The homepage loses its shared layout styles when hydration switches to the mobile composition. Icons expand to the page width, text loses its styling, and sections overlap in WebKit and Chromium. The prerendered GitHub graphic also flashes at full width before its stylesheet loads.

## Fix

- Keep shared homepage styles mounted across desktop and mobile layouts.
- Include lower-section stylesheet dependencies in the initial HTML.
- Check mobile layout, icon dimensions, typography, and the first-paint GitHub graphic before and after hydration; support running the same checks in WebKit.
- Document the WebKit release check.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

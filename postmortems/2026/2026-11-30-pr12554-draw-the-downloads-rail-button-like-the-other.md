---
pr: 12554
title: "fix(sidebar): draw the Downloads rail button like the other rail items"
date: 2026-11-30
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/footer-actions.test.tsx"
  - "apps/web/src/components/app/sidebar-next/footer-actions.tsx"
  - "apps/web/src/components/app/sidebar-next/nav-glyph.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): draw the Downloads rail button like the other rail items

[#12554](https://github.com/macro-inc/macro/pull/12554), merged 2026-11-30.

## Symptom

The Downloads rail button used a colored badge that stood out from neighboring actions.

## Root cause

In `footer-actions.tsx`, `DownloadsButton` used the update-button-style glyph treatment.

## Fix

Draw Downloads with the shared 24 px `NavGlyph` and ghost styling. Keep the matching active background and mark the decorative glyph hidden from assistive technology.

## How it was found

_not recorded_

## Prevention

Cover its active and inactive states in `apps/web/src/components/app/sidebar-next/footer-actions.test.tsx`.

## Prior art

None found.

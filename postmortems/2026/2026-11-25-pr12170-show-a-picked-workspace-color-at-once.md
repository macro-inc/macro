---
pr: 12170
title: "fix(onboarding): show a picked workspace color at once"
date: 2026-11-25
area: "onboarding"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/features/setup/components/WorkspaceIntro.tsx"
  - "apps/marketing/src/features/setup/components/workspace-intro.css"
  - "apps/web/src/features/onboarding/components/workspace-intro.css"
  - "apps/web/src/features/onboarding/components/workspace-intro.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): show a picked workspace color at once

[#12170](https://github.com/macro-inc/macro/pull/12170), merged 2026-11-25.

## Symptom

Workspace color selection on the first onboarding slide updated late and in steps on phones.

## Root cause

The accent variable animated for 220 ms and recomputed styles and painting for several large effects on every frame.

## Fix

The app and marketing copies of `workspace-intro.css` drop the accent transition and its property registration. The color changes in one frame while the burst animation remains.

## How it was found

A phone-sized Chromium trace measured style, raster, and time to show the selected color.

## Prevention

No new regression test added.

## Prior art

None found.

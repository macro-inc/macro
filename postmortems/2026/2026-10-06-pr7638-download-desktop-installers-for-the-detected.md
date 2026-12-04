---
pr: 7638
title: "fix(marketing): download desktop installers for the detected platform"
date: 2026-10-06
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/app/routes/RouteDownload.css"
  - "apps/marketing/src/app/routes/RouteDownload.tsx"
  - "apps/marketing/src/features/marketing/core/desktopDownloads.test.ts"
  - "apps/marketing/src/features/marketing/core/desktopDownloads.ts"
severity: user-facing
source: enriched
---

# fix(marketing): download desktop installers for the detected platform

[#7638](https://github.com/macro-inc/macro/pull/7638), merged 2026-10-06.

## Symptom

The desktop download button could fall back to a releases page when the newest release
only contained CLI binaries.

## Root cause

The download resolver fetched only the latest release, which could lack a desktop
installer.

## Fix

`apps/marketing/src/features/marketing/core/desktopDownloads.ts` finds the newest stable
installer for each platform and provides direct fallback downloads. `RouteDownload.tsx`
selects the Linux AppImage on desktop Linux and otherwise defaults to the Apple silicon
DMG.

## How it was found

_not recorded_

## Prevention

`apps/marketing/src/features/marketing/core/desktopDownloads.test.ts` covers platform
detection, installer selection, fallback, and release version display.

## Prior art

None found.

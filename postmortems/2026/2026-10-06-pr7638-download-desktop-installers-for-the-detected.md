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
source: backfilled
---

# fix(marketing): download desktop installers for the detected platform

[#7638](https://github.com/macro-inc/macro/pull/7638), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The download button could send visitors to GitHub's releases page when the newest release contained only CLI binaries. It now finds the newest stable desktop installer for each platform and keeps direct installer fallbacks available while loading or if the API fails.

The page uses one button that detects desktop Linux and serves the x86_64 AppImage; other browsers default to the Apple silicon DMG, with the selected platform labeled explicitly. It says “Available for macOS and Linux,” shows the selected installer's release version beneath “All releases,” and uses the site's Roboto Slab heading typography.

Validation:
- All 225 marketing tests pass, including release selection, platform detection, and version coverage.
- Marketing TypeScript and standalone boundary checks pass.
- Formatting, `just check`, and `git diff --check` pass.
- Chromium checks with macOS and Linux user agents confirm actual downloads, API-failure fallbacks, version display, and desktop/mobile layouts without browser errors.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/marketing/core/desktopDownloads.test.ts`

## Prior art

_not recorded_

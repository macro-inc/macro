---
pr: 12060
title: "fix(sidebar): hide the rail's Downloads button in the desktop app"
date: 2026-11-24
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/footer-actions.test.tsx"
  - "apps/web/src/components/app/sidebar-next/footer-actions.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(sidebar): hide the rail's Downloads button in the desktop app

[#12060](https://github.com/macro-inc/macro/pull/12060), merged 2026-11-24.

## Symptom

The installed desktop app showed a Downloads button in the sidebar rail even though it could only show phone download codes.

## Root cause

`DownloadsButton` checked Settings tab availability without checking the native desktop platform.

## Fix

Hide the rail action on desktop in `footer-actions.tsx`. The Downloads Settings tab remains accessible for mobile app links.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/sidebar-next/footer-actions.test.tsx` checks navigation from the browser action.

## Prior art

None found.

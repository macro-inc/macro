---
pr: 8426
title: "fix(marketing): change /download page to coming soon"
date: 2026-10-21
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/app/routes/RouteDownload.tsx"
severity: user-facing
source: enriched
---

# fix(marketing): change /download page to coming soon

[#8426](https://github.com/macro-inc/macro/pull/8426), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Replace desktop installer actions on the marketing download page with a Coming Soon heading and metadata. Remove platform detection and release lookups from `RouteDownload.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#7638](https://github.com/macro-inc/macro/pull/7638): Added the platform-specific installer behavior that the page now removes.

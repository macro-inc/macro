---
pr: 7702
title: "fix(ios): fetch production PostHog key from Doppler"
date: 2026-10-07
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/README.md"
  - "apps/web/scripts/ios-build.sh"
  - "apps/web/tauri/src-tauri/README.md"
severity: user-facing
source: enriched
---

# fix(ios): fetch production PostHog key from Doppler

[#7702](https://github.com/macro-inc/macro/pull/7702), merged 2026-10-07.

## Symptom

Local iOS release builds required manually supplying the analytics key.

## Root cause

The build launcher had no fallback for an unset `VITE_POSTHOG_API_KEY`.

## Fix

Have `ios-build.sh` use the existing environment value or fetch it from the configured release secret store. Export the value for the frontend build and stop with setup instructions if it is missing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

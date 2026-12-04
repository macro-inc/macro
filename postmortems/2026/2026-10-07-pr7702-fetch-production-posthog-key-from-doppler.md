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
source: backfilled
---

# fix(ios): fetch production PostHog key from Doppler

[#7702](https://github.com/macro-inc/macro/pull/7702), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Local iOS release builds previously needed a manually configured PostHog key, leading to a separate branch with the key in `.env.production`. `just ios-build` now uses an existing `VITE_POSTHOG_API_KEY` environment variable or fetches it from Doppler `web-release/prd`, then exports it before building the frontend. Missing or empty keys stop the build with setup instructions. No env file is created.

Updated the frontend and Tauri build documentation.

Validation:
- Seven stubbed launcher scenarios passed: supplied key, Doppler fallback, empty environment fallback, `--no-update` forwarding, Doppler failure, empty Doppler response, and missing CLI.
- Real Doppler fetch returned a nonempty key without printing or saving its value.
- `bash -n`, `git diff --check`, and `just check` passed.
- Full Xcode build was not run.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

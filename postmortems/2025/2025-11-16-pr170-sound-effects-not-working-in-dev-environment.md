---
pr: 170
title: "Fix sound effects not working in dev environment"
date: 2025-11-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/util/sound.ts"
severity: user-facing
source: backfilled
---

# Fix sound effects not working in dev environment

[#170](https://github.com/macro-inc/macro/pull/170), merged 2025-11-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use import.meta.env.BASE_URL to respect Vite's base path configuration. This ensures sound paths resolve correctly in both localhost (/) and dev (/app) environments.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

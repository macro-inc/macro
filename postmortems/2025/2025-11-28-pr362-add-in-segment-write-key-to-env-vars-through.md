---
pr: 362
title: "fix(ci): add in SEGMENT_WRITE_KEY to env vars through github workflow"
date: 2025-11-28
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-web-app-dev-push.yml"
  - ".github/workflows/deploy-web-app.yml"
  - ".github/workflows/release-production.yml"
severity: ci
source: backfilled
---

# fix(ci): add in SEGMENT_WRITE_KEY to env vars through github workflow

[#362](https://github.com/macro-inc/macro/pull/362), merged 2025-11-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR injects the VITE_SEGMENT_WRITE_KEY similar to how we inject other sensitive VITE specific environment variables

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

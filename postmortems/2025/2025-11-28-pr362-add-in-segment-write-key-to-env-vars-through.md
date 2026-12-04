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
source: enriched
---

# fix(ci): add in SEGMENT_WRITE_KEY to env vars through github workflow

[#362](https://github.com/macro-inc/macro/pull/362), merged 2025-11-28.

## Symptom

The web build ran without `VITE_SEGMENT_WRITE_KEY` in its environment.

## Root cause

The web deploy and production release workflows did not map the write-key secret to the Vite variable.

## Fix

Declare a required secret in `.github/workflows/deploy-web-app.yml` and expose it as `VITE_SEGMENT_WRITE_KEY` during the build. Pass the secret from `deploy-web-app-dev-push.yml` and set the same Vite variable in `release-production.yml`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 4032
title: "fix(ci): auto deploy lexical-service"
date: 2026-06-16
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-lexical-service-dev-push.yml"
  - ".github/workflows/deploy-lexical-service.yml"
  - ".github/workflows/release-production.yml"
severity: ci
source: enriched
---

# fix(ci): auto deploy lexical-service

[#4032](https://github.com/macro-inc/macro/pull/4032), merged 2026-06-16.

## Symptom

A push to main did not automatically deploy the Lexical service to development.

## Root cause

_not recorded_

## Fix

Add `deploy-lexical-service-dev-push.yml` to call the reusable deployment workflow on main pushes. Add the production call to `release-production.yml` and serialize deployments by environment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

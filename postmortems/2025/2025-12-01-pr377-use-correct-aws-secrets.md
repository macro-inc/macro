---
pr: 377
title: "fix(ci): use correct AWS secrets"
date: 2025-12-01
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-web-app-dev-push.yml"
  - ".github/workflows/release-production.yml"
severity: ci
source: enriched
---

# fix(ci): use correct AWS secrets

[#377](https://github.com/macro-inc/macro/pull/377), merged 2025-12-01.

## Symptom

_not recorded_

## Root cause

The dev and production deployment workflows read repository credentials from the `AWS_DEPLOYMENT_*` secret names.

## Fix

`deploy-web-app-dev-push.yml` and `release-production.yml` source the credentials from `AWS_ACCESS_KEY` and `AWS_SECRET_ACCESS_KEY`. The reusable jobs still receive the values through their existing deployment secret inputs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#75](https://github.com/macro-inc/macro/pull/75): Introduced explicit secret mappings for the same push-triggered development deployment.

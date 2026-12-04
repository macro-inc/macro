---
pr: 367
title: "fix(ci): correctly provide NPMRC_GH_TOKEN secret"
date: 2025-11-28
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-web-app-dev-push.yml"
  - ".github/workflows/deploy-web-app.yml"
severity: ci
source: enriched
---

# fix(ci): correctly provide NPMRC_GH_TOKEN secret

[#367](https://github.com/macro-inc/macro/pull/367), merged 2025-11-28.

## Symptom

_not recorded_

## Root cause

The development push caller in `.github/workflows/deploy-web-app-dev-push.yml` did not forward the package registry token to the reusable web deployment workflow.

## Fix

Forward the `NPMRC_GH_TOKEN` secret from `deploy-web-app-dev-push.yml`. Declare the secret as required in the `workflow_call` interface of `.github/workflows/deploy-web-app.yml`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#362](https://github.com/macro-inc/macro/pull/362): previously wired a deployment value through the same two workflows.

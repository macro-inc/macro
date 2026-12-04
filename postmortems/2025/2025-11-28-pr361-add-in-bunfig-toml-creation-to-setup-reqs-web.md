---
pr: 361
title: "fix(ci): add in bunfig.toml creation to setup-reqs-web action"
date: 2025-11-28
area: "ci"
crates: []
paths:
  - ".github/actions/setup-reqs-web/action.yml"
  - ".github/workflows/deploy-web-app.yml"
  - ".github/workflows/deploy-web-services.yml"
  - ".github/workflows/release-production.yml"
  - ".github/workflows/web-app-check-main.yml"
  - "js/app/.gitignore"
severity: ci
source: backfilled
---

# fix(ci): add in bunfig.toml creation to setup-reqs-web action

[#361](https://github.com/macro-inc/macro/pull/361), merged 2025-11-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds in the generation of the `bunfig.toml` to the `setup-reqs-web` job so that when bun install is run the token is present to download private npm packages.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

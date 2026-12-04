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
source: enriched
---

# fix(ci): add in bunfig.toml creation to setup-reqs-web action

[#361](https://github.com/macro-inc/macro/pull/361), merged 2025-11-28.

## Symptom

Web check and release jobs lacked the registry authentication needed by `bun install` to
download private packages.

## Root cause

The shared `.github/actions/setup-reqs-web/action.yml` action did not create the app's
Bun registry configuration or accept a registry credential.

## Fix

The action now accepts the registry credential and writes a scoped registry entry to
`js/app/bunfig.toml`. The affected workflows pass the credential and `js/app/.gitignore`
excludes the generated file.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

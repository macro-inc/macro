---
pr: 1011
title: "fix(ci): do not run gen-api unless rust files have changed"
date: 2026-01-15
area: "ci"
crates: []
paths:
  - ".github/workflows/web-app-check-main.yml"
severity: ci
source: enriched
---

# fix(ci): do not run gen-api unless rust files have changed

[#1011](https://github.com/macro-inc/macro/pull/1011), merged 2026-01-15.

## Symptom

The web app CI job regenerated API types for every PR, including changes outside the Rust backend. The PR body records that generation took about ten minutes per run.

## Root cause

`.github/workflows/web-app-check-main.yml` ran the generation step without a Rust source path check.

## Fix

The path filter exposes `api_changed` for changes that match `rust/cloud-storage/**/*.rs`. The workflow runs API generation only when that output is true.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

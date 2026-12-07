---
pr: 902
title: "fix(ci): trigger ci checks on draft being marked ready for review"
date: 2026-01-09
area: "ci"
crates: []
paths:
  - ".github/workflows/cargo-deny.yml"
  - ".github/workflows/cargo-workspace-dependency-check.yml"
  - ".github/workflows/code-check-cloud-storage.yml"
  - ".github/workflows/code-check-infra.yml"
  - ".github/workflows/web-app-check-main.yml"
severity: ci
source: enriched
---

# fix(ci): trigger ci checks on draft being marked ready for review

[#902](https://github.com/macro-inc/macro/pull/902), merged 2026-01-09.

## Symptom

Promoting a draft PR to ready for review did not trigger the affected CI checks.

## Root cause

The affected pull request workflows did not subscribe to `ready_for_review`.

## Fix

Add `ready_for_review` alongside `opened`, `synchronize`, and `reopened` in the Cargo dependency checks and the cloud storage, infrastructure, and web check workflows.

## How it was found

_not recorded_

## Prevention

Add the `ready_for_review` trigger to `.github/workflows/cargo-deny.yml`, `cargo-workspace-dependency-check.yml`, `code-check-cloud-storage.yml`, `code-check-infra.yml`, and `web-app-check-main.yml`.

## Prior art

None found.

---
pr: 56
title: "fix(ci): remove broken dependencies in release workflow"
date: 2025-11-11
area: "ci"
crates: []
paths:
  - ".github/workflows/release-production.yml"
severity: ci
source: enriched
---

# fix(ci): remove broken dependencies in release workflow

[#56](https://github.com/macro-inc/macro/pull/56), merged 2025-11-11.

## Symptom

The production release workflow had broken job dependencies on its web deploy job.

## Root cause

In `.github/workflows/release-production.yml`, `Deploy Web App` listed `typecheck`, `lint`, `test`, and `build` under `needs`.

## Fix

Set the web deploy job's `needs` to `build` alone. This removes the broken dependency references.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

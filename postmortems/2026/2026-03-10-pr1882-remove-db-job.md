---
pr: 1882
title: "fix: remove db job"
date: 2026-03-10
area: "repo"
crates: []
paths:
  - ".github/workflows/release-production.yml"
severity: ci
source: enriched
---

# fix: remove db job

[#1882](https://github.com/macro-inc/macro/pull/1882), merged 2026-03-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`.github/workflows/release-production.yml` comments out the `migrate-db` job. The downstream job's dependency on `migrate-db` is also disabled.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

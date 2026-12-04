---
pr: 7701
title: "fix(ci): use pg14 to match prod db version"
date: 2026-10-07
area: "ci"
crates: []
paths:
  - ".github/workflows/code_check_cloud_storage.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/configure_postgres.sh"
severity: ci
source: enriched
---

# fix(ci): use pg14 to match prod db version

[#7701](https://github.com/macro-inc/macro/pull/7701), merged 2026-10-07.

## Symptom

Cloud-storage CI could accept migrations that were incompatible with the deployed PostgreSQL major version.

## Root cause

The CI service container used PostgreSQL 18 while production used PostgreSQL 14.

## Fix

The workflow generator switches the pgvector image to `pg14`. `configure_postgres.sh` looks up that same image, and the generated workflow uses both changes.

## How it was found

_not recorded_

## Prevention

`.github/workflows/code_check_cloud_storage.yml` runs its database checks with the PostgreSQL 14 service.

## Prior art

None found.

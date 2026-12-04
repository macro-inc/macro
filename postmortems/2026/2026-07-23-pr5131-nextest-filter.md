---
pr: 5131
title: "fix(ci): nextest filter"
date: 2026-07-23
area: "ci"
crates: []
paths:
  - ".github/workflows/code_check_cloud_storage.yml"
  - "tooling/xtask/crates/xtask_nextest_filter/src/main.rs"
  - "tooling/xtask/crates/xtask_nextest_filter/src/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/compute_nextest_filter.sh"
severity: ci
source: enriched
---

# fix(ci): nextest filter

[#5131](https://github.com/macro-inc/macro/pull/5131), merged 2026-07-23.

## Symptom

Rust CI ran the full suite for changes with regenerated SQLx metadata, while some
embedded asset changes could skip consumer tests.

## Root cause

The nextest shell script treated every `.sqlx/` path as workspace-wide. The package
mapper also ignored shared assets that were outside package directories.

## Fix

`tooling/xtask/crates/xtask_workflows/src/workflows/scripts/compute_nextest_filter.sh`
and the generated workflow remove the SQLx wildcard from the full-suite trigger and
select zero tests for SQLx-only changes.
`tooling/xtask/crates/xtask_nextest_filter/src/main.rs` maps embedded assets to their
validated consumer packages.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_nextest_filter/src/test.rs` checks crate, unmapped file, and
embedded asset selection and scans source references for drift in the asset mapping.

## Prior art

- [#4295](https://github.com/macro-inc/macro/pull/4295): Allows CI to pass when a test filter selects no tests.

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
source: backfilled
---

# fix(ci): nextest filter

[#5131](https://github.com/macro-inc/macro/pull/5131), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

1. .sqlx/** no longer disables the filter — tooling/xtask/crates/xtask_workflows/src/workflows/scripts/compute_nextest_filter.sh, regenerated into .github/workflows/code_check_cloud_storage.yml via cargo x workflows (the diff is exactly that one hunk). Since the whole workspace shares the root .sqlx/ directory, any query-touching PR was tripping the "workspace-level change → run all tests" grep. That entry is gone, with a comment explaining why: the test job compiles queries against live Postgres (SQLX_OFFLINE is unset there), so .sqlx contents can't affect test outcomes, and the accompanying source change already maps the owning crate. A .sqlx-only regen PR still falls back to the full suite (no file maps to a package → empty filter).

2. Shared embedded assets are now mapped to their consumers — tooling/xtask/crates/xtask_nextest_filter/src/main.rs gained an EMBEDDED_ASSET_PACKAGES table mapping static_assets/ to the packages that embed those files at compile time. Previously a PR touching static_assets/schema.graphql alongside any crate change silently dropped the asset and skipped tests like complete_graph's SDL check. The table is validated against the workspace on every run (a crate rename fails the CI step loudly instead of silently matching nothing).

3. A drift test keeps the table honest — new src/test.rs scans every workspace package's Rust sources for references to the mapped prefixes and asserts the table matches, plus three behavioral tests on compute_filter (which I split out of run() for testability). The drift test proved itself immediately: it caught seed_cli, a real consumer I'd missed (include_bytes! of the markdown golden file in tooling/seed_cli/src/entity/scenario/apply.rs:43), and xtask_workflows (textual glob mentions — included since over-selecting is the safe direction and its rdeps closure is tiny).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

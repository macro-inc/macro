---
pr: 8748
title: "fix(soup): gate domain helpers on the feature their callers compile under"
date: 2026-10-24
area: "soup"
crates:
  - "soup"
paths:
  - ".github/workflows/code_check_cloud_storage.yml"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/domain/models.rs"
  - "tooling/just/rust.just"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/cargo_clippy.sh"
severity: user-facing
source: enriched
---

# fix(soup): gate domain helpers on the feature their callers compile under

[#8748](https://github.com/macro-inc/macro/pull/8748), merged 2026-10-24.

## Symptom

Clippy failed on the Soup crate with no features and with `ports` alone when warnings were denied.

## Root cause

Helpers in `domain/models.rs` compiled without the features that enabled their service and repository callers.

## Fix

`domain/models.rs` gates helpers on `ports` or `outbound` according to their callers. The cloud storage workflow and `rust.just` lint the two reduced feature sets.

## How it was found

Running Clippy with warnings denied exposed dead-code errors in both configurations.

## Prevention

`code_check_cloud_storage/test.rs` checks the new lint coverage, and `rust.just` and the generated workflow run both feature combinations.

## Prior art

None found.

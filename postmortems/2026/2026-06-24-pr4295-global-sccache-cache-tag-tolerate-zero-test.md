---
pr: 4295
title: "fix(ci): global sccache cache tag + tolerate zero-test filters"
date: 2026-06-24
area: "ci"
crates: []
paths:
  - ".github/actionlint.yaml"
  - ".github/workflows/code_check_cloud_storage.yml"
  - "rust/cloud-storage/tools/xtask/src/workflows/code_check_cloud_storage.rs"
  - "rust/cloud-storage/tools/xtask/src/workflows/runners.rs"
  - "rust/cloud-storage/tools/xtask/src/workflows/scripts/run_tests.sh"
  - "rust/cloud-storage/tools/xtask/src/workflows/vars.rs"
severity: ci
source: enriched
---

# fix(ci): global sccache cache tag + tolerate zero-test filters

[#4295](https://github.com/macro-inc/macro/pull/4295), merged 2026-06-24.

## Symptom

Rust CI failed with “no tests to run” for tooling-only changes. New branches also started with empty compiler caches and recompiled the workspace.

## Root cause

The nextest package filter could select no test binaries, while the generated workflow used a branch-scoped Namespace cache.

## Fix

Add `--no-tests=pass` to xtask's `run_tests.sh`. Set the shared `sccache-ci` tag through the runner generator, update the generated workflow, and allow the new runner label in `.github/actionlint.yaml`.

## How it was found

Tooling-only changes exposed the empty nextest selection with exit code 4.

## Prevention

The Rust workflow and xtask generator explicitly allow empty test selections, and actionlint recognizes the tagged runner label.

## Prior art

- [#4294](https://github.com/macro-inc/macro/pull/4294): The cargo-deny port is cited as an example of a tooling-only change that selects no tests.

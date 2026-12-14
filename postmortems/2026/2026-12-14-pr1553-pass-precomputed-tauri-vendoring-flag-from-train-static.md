---
pr: 1553
title: "fix(ci): pass precomputed tauri vendoring flag from train_static"
date: 2026-12-14
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/workflows/check_tauri_lockfiles.yml"
  - ".github/workflows/train_static.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/actions.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/check_tauri_lockfiles.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/post_merge_train.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/post_merge_train/test.rs"
severity: ci
source: written
---

# fix(ci): pass precomputed tauri vendoring flag from train_static

[#1553](https://github.com/macro-inc/macro-internal/pull/1553).

## Symptom

When `train_static.yml` ran on `refs/heads/train/checkpoint`, `Tauri lockfiles / check Tauri lockfiles` failed in `Filter changed paths` (`dorny/paths-filter`) with `fatal: could not read Username for 'https://github.com': No such device or address` (exit code 128).

## Root cause

`check_tauri_lockfiles.yml` checks out with `persist-credentials: false` and `fetch-depth: 1`, then calls `dorny/paths-filter` without an explicit `base`. On pull requests `dorny/paths-filter` queries the GitHub PR API, and on `main` it compares locally; on a non-`main`, non-PR branch (`train/checkpoint`), it runs `git fetch origin main train/checkpoint`, which fails against a private repository without persisted git credentials.

## Fix

Exported `VENDORING_PATHS` from `check_tauri_lockfiles.rs`, added an optional `run_vendoring` `workflow_call` input that skips `dorny/paths-filter` when provided, and updated `train_static.yml`'s `static-filter` (which already holds a blobless checkout and checkpoint `base`) to compute `tauri_vendoring` and pass it into `CallCheckTauriLockfiles`.

## How it was found

Live shadow-mode checkpoint run of `train_static.yml` on `refs/heads/train/checkpoint`.

## Prevention

Added `train_static_passes_precomputed_tauri_vendoring_flag` in `tooling/xtask/crates/xtask_workflows/src/workflows/post_merge_train/test.rs` asserting `train_static` computes and forwards `tauri_vendoring` and `check_tauri_lockfiles` skips `dorny/paths-filter` whenever `inputs.run_vendoring` is set.

## Prior art

- [#1545](https://github.com/macro-inc/macro-internal/pull/1545) `postmortems/2026/2026-12-14-pr1545-grant-tauri-lockfiles-pull-requests-read-in-train-static.md`: unblocked `train_static.yml` calling `check_tauri_lockfiles.yml` at startup by granting `pull-requests: read` on the caller job.

---
pr: 1545
title: "fix(ci): grant tauri-lockfiles pull-requests read in train_static"
date: 2026-12-14
area: "ci"
crates:
  - "xtask_workflows"
paths:
  - ".github/workflows/train_bisect.yml"
  - ".github/workflows/train_e2e.yml"
  - ".github/workflows/train_rust.yml"
  - ".github/workflows/train_static.yml"
  - ".github/workflows/train_web.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/post_merge_train.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/post_merge_cli.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/post_merge_report.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/post_merge_train.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/test.rs"
severity: ci
source: written
---

# fix(ci): grant tauri-lockfiles pull-requests read in train_static

[#1545](https://github.com/macro-inc/macro-internal/pull/1545).

## Symptom

On the first shadow-mode checkpoint of the post-merge CI train, `train_static.yml` ended immediately with `startup_failure` and zero created jobs. Separately, auditing the train scripts showed `reportBisectResult()` referenced undefined `failedJobs`/`failedTests`, and `post_merge_cli.ts` dropped active `FAST` indicators when `main` advanced or showed manual feature-branch dispatches as `main` train runs.

## Root cause

`train_static.yml` declared workflow-level `permissions: { contents: read }`, while one of its 17 called reusable workflows (`check_tauri_lockfiles.yml`) declares `permissions: { contents: read, pull-requests: read }`. GitHub Actions rejects any workflow at startup when a reusable callee requests a permission not granted by its caller job (or caller workflow), and neither `actionlint` nor `zizmor` validates cross-file reusable-workflow permission supersets.

## Fix

Granted job-level `permissions: { contents: read, pull-requests: read }` on the `tauri-lockfiles` call job in `post_merge_train.rs` while keeping all other `train_static` jobs at `contents: read`. Also removed the stray `failedJobs`/`failedTests` check from `reportBisectResult()` in `post_merge_report.ts` and filtered `post_merge_cli.ts` run lookups to `main` and `train/checkpoint` while rendering active fast-feedback runs by their actual run SHA.

## How it was found

Live shadow-mode rollout of the post-merge CI train on `macro-inc/macro-internal` (`train_static.yml` run ended `startup_failure`), followed by auditing the generated workflow and train CLI output.

## Prevention

Added repo-wide unit test `reusable_workflow_callers_cover_callee_permissions` in `tooling/xtask/crates/xtask_workflows/src/workflows/test.rs` asserting that every workflow with explicit `permissions` grants at least every top-level and job-level permission declared by each local reusable workflow it calls, plus TypeScript unit tests in `post_merge_train.test.ts` covering `reportBisectResult()` and `renderTrainStatus()`.

## Prior art

None found (searched `postmortems/` and `xtask_workflows` history for `startup_failure`, `workflow_call`, `reusable workflow`, `check_tauri_lockfiles`, and `pull-requests: read`).

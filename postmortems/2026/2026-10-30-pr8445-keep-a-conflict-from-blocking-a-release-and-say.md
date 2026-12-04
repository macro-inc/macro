---
pr: 8445
title: "fix(ci): keep a conflict from blocking a release and say why one failed"
date: 2026-10-30
area: "ci"
crates:
  - "web"
paths:
  - ".github/workflows/android-play-release.yml"
  - ".github/workflows/ios-app-store-release.yml"
  - ".github/workflows/ios-release-drift.yml"
  - ".github/workflows/ios-release-watch.yml"
  - ".github/workflows/release-label-check.yml"
  - ".github/workflows/web-app-check-main.yml"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/scripts/android-native.mjs"
  - "apps/web/scripts/android-version-check.test.ts"
  - "docs/development/android.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/android_play_release.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ios_app_store_release.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/android_release_head_guard.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/android_release_preconditions.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_native_tree.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_release_head_guard.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_release_preconditions.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/merge_result_native_check.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/pr_merge_commit.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/ios_native_check.rs"
severity: ci
source: enriched
---

# fix(ci): keep a conflict from blocking a release and say why one failed

[#8445](https://github.com/macro-inc/macro/pull/8445), merged 2026-10-30.

## Symptom

iOS releases could build and upload but refuse submission after the PR developed an unrelated merge conflict. The failure comment omitted the reason.

## Root cause

The native guard treated a missing GitHub merge result as proof that the base's native code changed. The workflow reported only a generic failure in its PR comment.

## Fix

The Android and iOS workflows share a merge-result guard that compares base native code with the branch point when no merge result is available. Refusals list relevant native file changes, and failure reporting includes the reason.

## How it was found

Two iOS release runs reproduced the refusal after builds completed.

## Prevention

The diff updates `apps/web/scripts/android-version-check.test.ts` and the workflows' native release check.

## Prior art

- [#8485](https://github.com/macro-inc/macro/pull/8485): Excluded documentation changes from the native hash used in release checks.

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
source: backfilled
---

# fix(ci): keep a conflict from blocking a release and say why one failed

[#8445](https://github.com/macro-inc/macro/pull/8445), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

#8386's iOS release built and uploaded 2.0.11 (190), then refused to submit it ([run](https://github.com/macro-inc/macro/actions/runs/39620750009)). Two things went wrong that are still true on `main`:

1. The PR had come to conflict with `main` while the build ran. The submission guard asks GitHub for the PR's merge result and treated "there is none" as "native code changed", though a conflict in any file gives the same answer.
2. The PR comment said only "failed, see the run"; the reason lived in the log.

The first has since recurred: #9077's iOS release ([run](https://github.com/macro-inc/macro/actions/runs/41017157658)) built, then refused to submit because the PR had come to conflict with `main`, though `main`'s iOS native code had not changed since that PR branched. The check below would have submitted it.

(A third, a README edit on `main` moving the native hash, is fixed on `main` already: #8485 excludes Markdown from it.)

## Fix

- **Shared `merge_result_native_check`** for both platforms' preconditions and head guards. GitHub's merge result decides when it exists. Without one (conflicts, or GitHub hasn't computed it yet) it compares `main`'s native code with the PR's branch point: if `main`'s hasn't moved, merging can only carry the build's own native code, so the release goes ahead. A refusal lists the native files `main` changed, with a compare link.
- **Native listings** back those file lists: `native_tree_listing` in `ios_native_tree.sh` and `android-native.mjs listing` print what each hash covers, and the hashes are now computed from them.
- **Failure comments carry the reason.** `steps::logged_run` tees a step's output to `$RUNNER_TEMP`; the comment names the failed step and, when it is a logged one, quotes the end of its output. Build and credential steps are not logged, since the comment isn't secret-masked.
- `pr_merge_commit` no longer emits error annotations; callers decide what a missing merge result means.
- A Markdown-only case in `android-version-check.test.ts` pins the existing exclusion for the Android check.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/android-version-check.test.ts`

## Prior art

_not recorded_

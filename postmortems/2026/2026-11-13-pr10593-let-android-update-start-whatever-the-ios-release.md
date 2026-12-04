---
pr: 10593
title: "fix(ci): let android-update start, whatever the iOS release is doing"
date: 2026-11-13
area: "ci"
crates:
  - "web"
paths:
  - ".github/workflows/android-play-release.yml"
  - ".github/workflows/ios-app-store-release.yml"
  - "apps/web/docs/ios-releases.md"
  - "docs/development/android.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/android_play_release.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/android_play_release/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ios_app_store_release.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/android_release_preconditions.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_release_preconditions.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/release_wait_for_checks.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/release_wait_for_checks.test.ts"
severity: ci
source: enriched
---

# fix(ci): let android-update start, whatever the iOS release is doing

[#10593](https://github.com/macro-inc/macro/pull/10593), merged 2026-11-13.

## Symptom

`android-update` could report CI has not run even after CI had completed, and the other store's release could block it.

## Root cause

The Android workflow used the first check named CI gate, which could be a job without the commit status description. The two release workflows carried separate readiness filters.

## Fix

The Android and iOS workflows use a shared check-wait script. It reads the descriptive CI status and excludes the other platform's release-only checks.

## How it was found

_not recorded_

## Prevention

`release_wait_for_checks.test.ts` covers duplicate CI gate entries and cross-platform checks, and `android_play_release/test.rs` covers workflow wiring.

## Prior art

None found.

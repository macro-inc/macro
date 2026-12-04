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
source: backfilled
---

# fix(ci): let android-update start, whatever the iOS release is doing

[#10593](https://github.com/macro-inc/macro/pull/10593), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

`android-update` could not start a release on any PR. The Android release preconditions check that CI has run by reading the description of the check named "CI gate". `gh pr checks` lists two entries with that name, the PR CI job and the commit status, and only the status says what CI did. The Android script read the first, which has no description, and stopped with "CI has not run". The iOS script had been corrected; the two drifted because each carried its own copy of the same loop.

Each release also ignored only its own checks when deciding whether the PR was ready:

- a release in flight on the other store held this one for thirty minutes and then refused it;
- a failed drift check or `android-play/*` status on the other platform blocked it outright.

The other store's release is not this one's gate. An upload that failed there, or is still in flight, should not hold this release back.

## Fix

- `release_wait_for_checks.sh`: the wait for the PR's other checks, as one script that both release workflows run, with the lookup that finds the gate's status. `RELEASE_LABEL` names the label in its messages.
- The checks a release does not wait on now include both platforms' release and drift checks and the `android-play/*` statuses. The native checks and what aggregates them stay ignored, as before. Every other check still counts.
- `android_release_preconditions.sh` and `ios_release_preconditions.sh` lose their copies of the loop. The generated workflow YAML follows.
- `release_wait_for_checks.test.ts` runs the script against listings of checks: either release starts although the other failed or is in flight; a release is refused when another check fails or stays pending, or when CI has not run.
- The Android and iOS release guides say which checks do not count.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/release_wait_for_checks.test.ts`

## Prior art

_not recorded_

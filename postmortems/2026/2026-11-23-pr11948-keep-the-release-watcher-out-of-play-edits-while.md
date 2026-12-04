---
pr: 11948
title: "fix(android): keep the release watcher out of Play edits while publishing"
date: 2026-11-23
area: "android"
crates: []
paths:
  - ".github/workflows/android-play-publish.yml"
  - ".github/workflows/android-release-watch.yml"
  - "docs/development/android.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/android_play_publish.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/android_play_publish/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/android_release_watch.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/android_play_publish_comment.js"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/android_release_watch.sh"
severity: internal
source: backfilled
---

# fix(android): keep the release watcher out of Play edits while publishing

[#11948](https://github.com/macro-inc/macro/pull/11948), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Google Play keeps one open edit per app, and opening an edit invalidates every other open one. Android Release Watch reads Play status through an edit every half hour. When a publish's upload ran at the same time, the upload failed with "This edit has expired, please create a new Edit."

## Fix

- **Watcher:** before each PR's Play read, the watcher checks for an unfinished run of `Android Play Publish` or `publish-android-play.yml`. If one is queued or running, it skips that PR until the next run. The read takes seconds and a publish run takes minutes to reach Play, so the two no longer overlap. If the runs can't be listed, the watcher fails that PR instead of reading Play. An edit-free read isn't possible: `applications.tracks.releases.list` doesn't return release notes or rollout status, and the watcher needs the provenance stamp and the completed rollout.
- **Publisher:** a failed upload to internal testing is retried once. The action opens a fresh edit each time. The retry can't release twice: either the first attempt failed before its commit, or it committed and Play refuses a second upload of the same version code. When the upload never succeeded, the failure comment now also says to bump if Play reports the version code as already used.
- **No shared concurrency group:** GitHub replaces a pending run in a group with the next one queued. A cron watcher run in a shared group could cancel a publish waiting behind another publish.
- `docs/development/android.md` describes both behaviours.

Not changed: `Android Play Publish` jobs for different PRs still use separate per-branch concurrency groups, so two PRs published at once can still invalidate each other's edits.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

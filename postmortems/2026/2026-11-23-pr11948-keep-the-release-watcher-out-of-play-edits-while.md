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
source: enriched
---

# fix(android): keep the release watcher out of Play edits while publishing

[#11948](https://github.com/macro-inc/macro/pull/11948), merged 2026-11-23.

## Symptom

A Google Play upload could fail with “This edit has expired, please create a new Edit.”

## Root cause

The release watcher opened a Play edit while the publisher had one open, and each new edit invalidates the previous one.

## Fix

Skip the watcher's Play read while a publish run is active. Retry a failed internal upload once using a fresh edit.

## How it was found

_not recorded_

## Prevention

Cover the publish workflow in `tooling/xtask/crates/xtask_workflows/src/workflows/android_play_publish/test.rs`.

## Prior art

None found.

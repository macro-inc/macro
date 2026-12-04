---
pr: 8184
title: "fix(desktop): publish update feed from release commit"
date: 2026-10-19
area: "desktop"
crates: []
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_desktop_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/publish_desktop_updates.sh"
severity: ci
source: backfilled
---

# fix(desktop): publish update feed from release commit

[#8184](https://github.com/macro-inc/macro/pull/8184), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Bootstrap the `desktop-stable` update channel from the checked-out release commit SHA, which GitHub accepts as a release target.
- Let an equal-version rerun finish marking the versioned release latest, while keeping older releases from replacing the feed.
- Exercise first publication, equal-version recovery, and older-version rejection with mocked GitHub commands.

## How it was found

_not recorded_

## Prevention

- `env -u SQLX_OFFLINE cargo test -p xtask_workflows` (78 passed)
- `cargo x workflows --check`
- `just check`

The already-published `v2026.10.16.0` updater was recovered from its existing signed artifacts without rebuilding. Both signatures were verified, and the public `desktop-stable/latest.json` now serves version `2026.1016.0` for macOS and Linux.

## Prior art

_not recorded_

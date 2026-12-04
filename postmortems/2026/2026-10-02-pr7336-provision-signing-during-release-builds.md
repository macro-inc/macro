---
pr: 7336
title: "fix(android): provision signing during release builds"
date: 2026-10-02
area: "android"
crates:
  - "web"
paths:
  - "apps/web/justfile"
  - "apps/web/scripts/android-launcher.test.ts"
  - "apps/web/scripts/android-release.test.ts"
  - "apps/web/scripts/android-release.ts"
  - "apps/web/scripts/android.sh"
  - "docs/ANDROID_DEVELOPMENT.md"
severity: user-facing
source: backfilled
---

# fix(android): provision signing during release builds

[#7336](https://github.com/macro-inc/macro/pull/7336), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Android release builds previously failed with `Release builds require keystore.properties` unless developers provisioned signing manually. `just android-build` now prepares missing signing before compilation, fetching the existing upload key from Doppler into the private `~/.macro-android-signing` directory and reusing it across worktrees.

Existing local and CI signing configurations take precedence. Development/debug builds skip release signing setup, and broken symlinks or incomplete signing directories fail without replacing files. The Android development guide documents automatic setup and manual overrides.

Validation:
- Android release, launcher, and Firebase script tests: 48 passed.
- `just check` passed.
- Shell syntax and diff whitespace checks passed.
- A full APK build was not run.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/android-launcher.test.ts`
- `apps/web/scripts/android-release.test.ts`

## Prior art

_not recorded_

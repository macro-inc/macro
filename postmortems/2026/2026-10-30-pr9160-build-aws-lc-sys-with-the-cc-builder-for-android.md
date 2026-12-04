---
pr: 9160
title: "fix(nix): build aws-lc-sys with the cc builder for Android targets"
date: 2026-10-30
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): build aws-lc-sys with the cc builder for Android targets

[#9160](https://github.com/macro-inc/macro/pull/9160), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Found during Android offline and OTA qualification (MACRO-4347). Building the Android app from the repository's `tauri-android` Nix shell stops in aws-lc-sys:

```
Android: Neither the NDK or a standalone toolchain was found.
CMake was unable to find a build program corresponding to "Unix Makefiles".
```

The default dev shell sets `AWS_LC_SYS_CMAKE_BUILDER=1` for the Zig-based lambda builds, and `tauri-android` inherits it. For Android targets CMake then has to locate the NDK on its own, and nothing in the shell tells it where. CI's Play release job uses the default shell on a hosted runner and only gets past this because the runner image exports its own NDK location, which need not match the NDK Rust builds with. No recent CI run has reached that build step.

## Fix

The default dev shell keeps the CMake builder for everything else but sets `AWS_LC_SYS_CMAKE_BUILDER_<target>=0` for the four Android targets, so aws-lc-sys uses its default cc builder with the NDK clang that the Tauri Android build already sets as `TARGET_CC`.

Reproduced with the CI build command (`just android-build --apk false --aab true --ci`, aarch64) inside `nix develop .#tauri-android`: it failed in aws-lc-sys before this change and built past it with this change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 7637
title: "fix(ios): isolate Xcode native tools from Nix builds"
date: 2026-10-06
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/justfile"
  - "apps/web/package.json"
  - "apps/web/scripts/ios-build.sh"
  - "apps/web/scripts/ios-dev.sh"
  - "apps/web/scripts/ios-native-env.sh"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/gen/apple/app.xcodeproj/project.pbxproj"
  - "apps/web/tauri/src-tauri/gen/apple/project.yml"
  - "nix-support/node_modules-hashes.json"
  - "rust-toolchain.toml"
severity: user-facing
source: backfilled
---

# fix(ios): isolate Xcode native tools from Nix builds

[#7637](https://github.com/macro-inc/macro/pull/7637), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

iOS builds launched from Nix could select the macOS compiler wrapper for iOS dependencies, fail host links with `library not found for -liconv`, or leave Xcode connecting to a stale Tauri options server.

Share Xcode compiler/linker setup between `just ios-dev` and `just ios-build`, keeping frontend/WASM preparation in the original shell and preserving the selected, pinned Rust toolchain. Declare the device Rust target, validate target availability before building, and use a consistent macOS temporary directory for the CLI and Xcode phase. Add `just ios-build --no-update`, retaining the old recipe as a compatibility alias. Preserve all current main-branch WASM preparation steps.

Validation:
- `just check`, shell syntax checks, Xcode project plist validation, and matching XcodeGen/generated build scripts passed.
- Checked dev/build/default-feature argument routing, custom ports, and separation of frontend and native environments.
- Device native libraries and the live Xcode simulator Rust phase previously completed successfully; the native Tauri source and Nix configuration are unchanged by the move to main. Full signed app packaging was not rerun.

These remain local Xcode workflows: fully reproducible release builds also require a pinned Xcode/SDK environment.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

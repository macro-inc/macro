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
source: enriched
---

# fix(ios): isolate Xcode native tools from Nix builds

[#7637](https://github.com/macro-inc/macro/pull/7637), merged 2026-10-06.

## Symptom

iOS builds launched from Nix could select a macOS compiler wrapper, fail to link `libiconv`, or leave Xcode attached to stale Tauri options.

## Root cause

Native builds inherited the Nix compiler and linker context. The CLI and Xcode phase could also resolve Tauri options under different temporary directories.

## Fix

`ios-dev.sh` and `ios-build.sh` share `ios-native-env.sh` to select Xcode tools after frontend and WASM preparation. The helper validates the pinned Rust target and uses a shared macOS temporary directory.

## How it was found

_not recorded_

## Prevention

The helper in `apps/web/scripts/ios-native-env.sh` validates target availability before native compilation.

## Prior art

None found.

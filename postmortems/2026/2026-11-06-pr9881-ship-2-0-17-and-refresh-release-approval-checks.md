---
pr: 9881
title: "fix(ios): ship 2.0.17 and refresh release approval checks"
date: 2026-11-06
area: "ios"
crates:
  - "web"
paths:
  - ".github/workflows/ios-release-watch.yml"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/min-native-build.json"
  - "apps/web/tauri/src-tauri/gen/apple/NotificationServiceExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/ShareExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/project.yml"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ios_release_watch.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ios_release_watch/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_release_watch.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_release_watch.test.ts"
severity: user-facing
source: enriched
---

# fix(ios): ship 2.0.17 and refresh release approval checks

[#9881](https://github.com/macro-inc/macro/pull/9881), merged 2026-11-06.

## Symptom

After updating or reinstalling iOS 2.0.16, API calls could fail on first launch and sign-in could not request a code. Devices without an eligible network could remain on the bad bundle.

## Root cause

The native release embedded a web revision with recursive fetch interception. Its over-the-air repair depended on the bundle downloader's connectivity criteria.

## Fix

`tauri.ios.conf.json` and `min-native-build.json` move to iOS 2.0.17 build 198. `ios-release-watch.yml` also refreshes failed native checks in the earlier standalone web workflow on the same head.

## How it was found

_not recorded_

## Prevention

The iOS release watcher Rust and script tests under `tooling/xtask/crates/xtask_workflows/src/workflows/` cover the approval check refresh.

## Prior art

- [#9506](https://github.com/macro-inc/macro/pull/9506): Fixed the native fetch recursion absent from the earlier embedded bundle.

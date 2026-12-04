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
source: backfilled
---

# fix(ios): ship 2.0.17 and refresh release approval checks

[#9881](https://github.com/macro-inc/macro/pull/9881), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

iOS 2.0.16 (197) embeds the web bundle built from its release branch
(`2.5.0+239bca453c`). That branch last merged `main` before the fix for the
native fetch recursion (#9506) landed, so the embedded bundle still sends
every request back into its own `window.fetch` override. When the prod deploy
raised the native floor to 197, users updated from the App Store. The first
launch after an update or a reinstall then fails every API request: the app
shows "Unable to connect. Please check your network", and sign-in codes are
never requested.

The bundle updater replaces the embedded bundle with the fixed OTA bundle, but
on iOS it downloads only when the network reports Wi-Fi or Ethernet
(`should_download_now`). Users on Wi-Fi recover within seconds. Users on
cellular, or on a VPN whose path reports "other", stay on the broken bundle.
In the first two hours after release, about half of the 2.0.16 installs that
started on the embedded bundle had not left it.

The release approval watcher only searched the new PR CI workflow, so
failed checks from the earlier standalone web workflow stayed red after
approval. Recheck both workflow generations on the exact PR head.

## Fix

- `just ios-bump` from current `main`: 2.0.17 (198) in
  `tauri/src-tauri/tauri.ios.conf.json` and the generated Apple metadata, so
  the App Store build embeds a bundle that includes #9506.
- Raises the iOS floor in `min-native-build.json` to 198. Once this deploys,
  installs on 197 are prompted to update, including those stuck on the
  embedded bundle.

- Refresh failed iOS approval checks from both the current PR CI run and
  the earlier standalone web workflow, with retries bounded per run.
- Cover the workflow migration with regression scenarios and document the
  approval recheck behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_release_watch.test.ts`

## Prior art

_not recorded_

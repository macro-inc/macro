---
pr: 3892
title: "fix(tauri): proper package resolution for xcode builds"
date: 2026-06-09
area: "tauri"
crates: []
paths:
  - "js/app/justfile"
  - "js/app/scripts/prepare-tauri-ios-api.mjs"
  - "js/app/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
severity: user-facing
source: backfilled
---

# fix(tauri): proper package resolution for xcode builds

[#3892](https://github.com/macro-inc/macro/pull/3892), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes clean-checkout Xcode build failures (Missing package product
  'tauri-plugin-call-kit' / Missing package product 'Tauri') when building the iOS
  app.

  Root cause: CallKit is the one local plugin wired into the generated Xcode project
  as a SwiftPM package (for LiveKit binary-framework resolution, embedding, and
  signing). Its Package.swift depends on the gitignored `../.tauri/tauri-api`, which is
  normally created by the plugin's cargo build script — but `cargo` only runs inside
  xcodebuild's "Build Rust Code" phase, after Xcode has already resolved SwiftPM
  packages. On a clean checkout (or fresh DerivedData) the dependency doesn't exist
  yet and resolution fails. Builds only worked locally because previously-generated
  state had warmed the path.

  Fix: Add `scripts/prepare-tauri-ios-api.mjs`, run automatically before the `ios-dev` /
  `ios-build` / `ios-build-no-update` just recipes. It locates the resolved tauri crate
  via cargo metadata --locked and copies its mobile/ios-api Swift package into
  `callkit_plugin/.tauri/tauri-api` — the same source path and exclude filter (.build,
  Package.resolved, Tests) Tauri's own plugin build uses, so the prepared copy is
  byte-identical to what callkit_plugin/build.rs later refreshes. The other local plugins use
  Tauri's standard ios_path flow, which self-provisions inside the cargo build, so only CallKit
  needs preparation.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

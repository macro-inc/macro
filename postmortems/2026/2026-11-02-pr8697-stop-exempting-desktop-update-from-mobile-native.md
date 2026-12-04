---
pr: 8697
title: "fix(tauri): stop exempting desktop_update from mobile native gates"
date: 2026-11-02
area: "tauri"
crates:
  - "web"
paths:
  - ".github/workflows/ios-app-store-release.yml"
  - ".github/workflows/ios-release-drift.yml"
  - ".github/workflows/ios-release-watch.yml"
  - ".github/workflows/web-app-check-main.yml"
  - "apps/web/scripts/android-native.mjs"
  - "apps/web/scripts/android-version-check.test.ts"
  - "apps/web/scripts/ios-app-store.mjs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_native_tree.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/ios_native_check.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/test.rs"
severity: user-facing
source: enriched
---

# fix(tauri): stop exempting desktop_update from mobile native gates

[#8697](https://github.com/macro-inc/macro/pull/8697), merged 2026-11-02.

## Symptom

Changes to the native update status code could bypass iOS and Android native gates.

## Root cause

The path classifiers treated `desktop_` as desktop-only, even though `desktop_update` and its status type compile into mobile builds.

## Fix

Narrow the desktop exclusion in the native hash and workflow filters to the supported desktop path forms. Include `desktop_update` in mobile gate inputs.

## How it was found

Development validation found edits to the update module left both platform hashes unchanged.

## Prevention

Add path coverage in `apps/web/scripts/android-version-check.test.ts` and `tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/test.rs`.

## Prior art

- [#8441](https://github.com/macro-inc/macro/pull/8441): Earlier native gate change whose follow-up validation revealed the exclusion.

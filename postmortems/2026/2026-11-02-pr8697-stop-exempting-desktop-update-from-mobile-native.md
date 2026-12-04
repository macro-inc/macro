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
source: backfilled
---

# fix(tauri): stop exempting desktop_update from mobile native gates

[#8697](https://github.com/macro-inc/macro/pull/8697), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Follow-up to #8441, which was validated on dev at deployed 70c8952e (Deploy on Push run https://github.com/macro-inc/macro/actions/runs/40035894822). Task: MACRO-4055 https://macro.com/app/task/01a16b27-d2bf-747f-ba57-30c0ab32dafe

The native gates treat any path component starting with `desktop_` as desktop-only, on the claim that the `desktop_*` modules are `cfg(desktop)`. `desktop_update` isn't:

- `lib.rs` declares `mod desktop_update;` unconditionally, and that module declares `mod state;` the same way.
- `get_native_update_status` and `restart_native_update` are registered on every platform. Their mobile branches return `Status::Disabled`, serialized by `state.rs`, or an app-store error.

At 70c8952e, an edit to `src-tauri/src/desktop_update.rs` or `desktop_update/state.rs` leaves both the iOS and the Android native hashes unchanged. The iOS Native Check path filter skips these files too. So a change to the `Status` wire format could merge without a mobile release.

## Fix

`desktop` is now exempt only as a whole path component: `desktop/`, `desktop.*` and `desktop-*`. The `desktop_` prefix no longer counts. The change applies to all of the following:

- `ios_native_tree.sh`
- `ios-app-store.mjs`
- the Android gate (`androidExclude`)
- the iOS Native Check path filter
- the regenerated workflows

`src/desktop/`, `desktop_update/desktop/` and `desktop-cef` stay exempt. New tests pin the classification for both gates.

Hash probes at this branch:

| Edited file | iOS / Android hash |
| --- | --- |
| `src/desktop/macrod.rs` | unchanged |
| `desktop_update/desktop.rs` | unchanged |
| `desktop-cef/src/main.rs` | unchanged |
| `src/lib.rs` | changed |
| `desktop_update.rs` | changed |
| `desktop_update/state.rs` | changed |

This PR touches no files under `apps/web/tauri`, so it trips neither gate. The iOS hash definition does change again. The next PR that changes native iOS code will need a release regardless.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/android-version-check.test.ts`

## Prior art

_not recorded_

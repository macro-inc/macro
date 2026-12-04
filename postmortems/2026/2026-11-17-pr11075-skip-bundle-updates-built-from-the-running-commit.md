---
pr: 11075
title: "fix(desktop): skip bundle updates built from the running commit"
date: 2026-11-17
area: "desktop"
crates:
  - "native_app_service"
  - "web"
paths:
  - "apps/web/scripts/desktop-release.mjs"
  - "apps/web/scripts/write-bundle-manifest.mjs"
  - "apps/web/scripts/write-bundle-manifest.test.mjs"
  - "apps/web/tauri/desktop-release.json"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/models.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/inbound/plugin.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/api_client.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/api_client/test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/system_info.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/build.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "crates/native_app_service/src/domain/models.rs"
  - "crates/native_app_service/src/domain/service.rs"
  - "crates/native_app_service/src/inbound.rs"
  - "crates/native_app_service/src/tests.rs"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: backfilled
---

# fix(desktop): skip bundle updates built from the running commit

[#11075](https://github.com/macro-inc/macro/pull/11075), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a1ea26-02d1-7dc5-8c5c-4d8801416f80

## Fix

A desktop release numbers its embedded bundle by commit time while the web deploy numbers the OTA bundle from the same commit by its later build time, so the server always offered it. The release now records its commit in the embedded manifest, the desktop updater sends it as `current_git_sha` while the embedded bundle is active, and the server returns no update when the deployed bundle comes from that commit.

## How it was found

_not recorded_

## Prevention

- New tests: server same-commit/other-commit and route param (`cargo test -p native_app_service`), updater sends the sha only while embedded and URL encoding (`cargo test -p macro_bundle_updater_plugin`), `GIT_SHA` in `write-bundle-manifest.test.mjs`.
- After `desktop-release.mjs prepare refs/tags/v2026.11.17.0` on a dirty tree, `nix eval .#packages.x86_64-linux.tauri-frontend.buildPhase` contains `GIT_SHA='<HEAD sha>'`; `build.rs` emits `MACRO_EMBEDDED_BUNDLE_GIT_SHA` from a manifest with `gitSha` (`cargo check -p app`). No full Nix desktop build was run.
- Rollout: old clients send no sha and old servers ignore it; the fix takes effect from the first desktop release built after the server deploys. Mobile behaviour is unchanged (sha sent on desktop only).

## Prior art

_not recorded_

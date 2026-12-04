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
source: enriched
---

# fix(desktop): skip bundle updates built from the running commit

[#11075](https://github.com/macro-inc/macro/pull/11075), merged 2026-11-17.

## Symptom

The desktop updater downloaded an OTA bundle immediately after release even when both bundles came from the same commit.

## Root cause

The embedded bundle used commit time for its build number while OTA used its later build time. The server compared those numbers without seeing that the embedded source revision matched.

## Fix

`desktop-release.mjs` records the commit and `write-bundle-manifest.mjs` writes it into the embedded manifest. The updater reports it only while the embedded bundle is active, and the service suppresses a same-commit update.

## How it was found

Production update spans showed the embedded build number followed within seconds by an OTA build from the same revision.

## Prevention

`write-bundle-manifest.test.mjs`, `macro_bundle_updater_plugin/src/outbound/api_client/test.rs`, and `crates/native_app_service/src/tests.rs` cover commit propagation and update selection.

## Prior art

None found.

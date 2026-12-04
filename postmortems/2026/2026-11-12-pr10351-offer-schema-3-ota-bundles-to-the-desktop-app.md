---
pr: 10351
title: "fix(desktop): offer schema 3 OTA bundles to the desktop app"
date: 2026-11-12
area: "desktop"
crates:
  - "native_app_service"
  - "web"
paths:
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/models.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/models/test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/api_client.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/api_client/test.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "crates/native_app_service/src/domain/models.rs"
  - "crates/native_app_service/src/domain/service.rs"
  - "crates/native_app_service/src/inbound.rs"
  - "crates/native_app_service/src/tests.rs"
severity: user-facing
source: enriched
---

# fix(desktop): offer schema 3 OTA bundles to the desktop app

[#10351](https://github.com/macro-inc/macro/pull/10351), merged 2026-11-12.

## Symptom

Desktop clients did not receive frontend OTA updates from schema 3 manifests.

## Root cause

Both the endpoint and updater returned no minimum build for desktop targets on schema 3 manifests.

## Fix

`BundleManifest` uses the shared minimum for desktop, and the update client declares its supported schema in each request. The service filters out schemas newer than desktop clients declare and treats missing declarations as schema 2.

## How it was found

_not recorded_

## Prevention

`crates/native_app_service/src/tests.rs` and the updater plugin's `src/domain/models/test.rs` and `src/outbound/api_client/test.rs` cover desktop selection, minima, and schema negotiation.

## Prior art

None found.

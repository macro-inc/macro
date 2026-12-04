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
source: backfilled
---

# fix(desktop): offer schema 3 OTA bundles to the desktop app

[#10351](https://github.com/macro-inc/macro/pull/10351), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Production frontend bundles have carried schema 3 manifests (separate Android and iOS floors) since October. Both the bundle endpoint (`native_app_service`) and the desktop updater plugin resolve no minimum for desktop targets on schema 3, so the endpoint answers "no update" and desktop installs never receive a frontend OTA. Merged frontend fixes only reach the desktop app with a native release.

## Fix

- Desktop reads the existing shared `minNativeBuild` (`MIN_NATIVE_BUILD`, currently 0) from schema 3 manifests, in both the endpoint and the updater.
- The updater sends `manifest_schema=3` with each check. The endpoint offers desktop no bundle whose schema is newer than the one the updater declares; a missing parameter counts as schema 2. Desktop updaters from before this change reject schema 3 after downloading it, so they keep their bundle instead of downloading one on every check. They still pick up OTA once the native update installs.
- This replaces an earlier floor derived from desktop release numbers. Those come from hand-typed tags and are not monotonic (`v2026.10.7` and `v2026.10.8` were three-part tags, `v2026.10.18.0` was cut on Oct 17), so a floor based on them could lock out later releases.

Rollout: OTA reaches desktop once this endpoint is deployed and a desktop release containing the updater change is installed. Ordering does not matter: an old endpoint ignores the parameter and keeps answering "no update".

Macro agent session: https://macro.com/app/agent/078e1172-a136-5bc5-9b34-decf6bc6df62

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/native_app_service/src/tests.rs`

## Prior art

_not recorded_

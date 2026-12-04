---
pr: 3915
title: "fix(ios): disable auto-update with flag"
date: 2026-06-09
area: "ios"
crates: []
paths:
  - "js/app/tauri/macro_bundle_updater_plugin/src/inbound/plugin.rs"
  - "js/app/tauri/src-tauri/Cargo.toml"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(ios): disable auto-update with flag

[#3915](https://github.com/macro-inc/macro/pull/3915), merged 2026-06-09.

## Symptom

iOS builds with automatic updates disabled could still restore a cached bundle or start an automatic update check.

## Root cause

The bundle updater plugin's startup path lacked an auto-update switch, and the resume logic still scheduled a check for builds without the feature.

## Fix

Configure `MacroBundleUpdaterPlugin` with the `auto_apply_update` feature state and skip automatic startup work when disabled. Remove the disabled-build resume check while retaining explicit update commands.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3714](https://github.com/macro-inc/macro/pull/3714): Earlier bundle updater changes in the same plugin and app initialization.

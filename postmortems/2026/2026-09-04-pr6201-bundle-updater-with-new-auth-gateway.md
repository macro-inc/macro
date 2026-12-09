---
pr: 6201
title: "fix(app): bundle updater with new auth gateway"
date: 2026-09-04
area: "app"
crates:
  - "web"
paths:
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/api_client.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/api_client/test.rs"
severity: user-facing
source: enriched
---

# fix(app): bundle updater with new auth gateway

[#6201](https://github.com/macro-inc/macro/pull/6201), merged 2026-09-04.

## Symptom

The native bundle updater could send its check request to the wrong path on the auth gateway.

## Root cause

`BundleClient` cleared the configured base path before adding the update endpoint segments.

## Fix

Build the check URL in `api_client.rs` while retaining the gateway path prefix. Clear query and fragment components before adding the request parameters.

## How it was found

_not recorded_

## Prevention

`macro_bundle_updater_plugin/src/outbound/api_client/test.rs` checks URL construction with an auth path prefix.

## Prior art

None found.

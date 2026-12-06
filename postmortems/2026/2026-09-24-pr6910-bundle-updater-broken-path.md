---
pr: 6910
title: "fix: bundle updater broken path"
date: 2026-09-24
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/api_client.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/api_client/test.rs"
severity: user-facing
source: enriched
---

# fix: bundle updater broken path

[#6910](https://github.com/macro-inc/macro/pull/6910), merged 2026-09-24.

## Symptom

The app bundle updater could build an incorrect update-check URL with a trailing slash in the gateway base.

## Root cause

`BundleClient` appended path segments without removing the empty trailing segment.

## Fix

`api_client.rs` calls `pop_if_empty` before appending the update path. Both forms of the gateway base keep its prefix and produce the same update-check URL.

## How it was found

_not recorded_

## Prevention

`update_check_url_joins_gateway_prefix_with_or_without_trailing_slash` in `api_client/test.rs` covers both URL forms.

## Prior art

- [#6201](https://github.com/macro-inc/macro/pull/6201): Updated the bundle updater to use the auth gateway.

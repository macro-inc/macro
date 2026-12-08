---
pr: 3800
title: "fix(authentication_service): try to load config from APP_SETTINGS_JSON"
date: 2026-06-05
area: "authentication_service"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/config.rs"
severity: user-facing
source: enriched
---

# fix(authentication_service): try to load config from APP_SETTINGS_JSON

[#3800](https://github.com/macro-inc/macro/pull/3800), merged 2026-06-05.

## Symptom

The authentication service could miss configuration values supplied only in the bundled JSON environment variable.

## Root cause

`authentication_service/src/config.rs` read settings directly from per-key environment variables.

## Fix

`read_config_value` reads a key from `APP_SECRETS_JSON` and falls back to its individual environment variable. The required and optional readers and `BASE_URL` use that helper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3796](https://github.com/macro-inc/macro/pull/3796): Earlier authentication service change to support synchronized secrets.

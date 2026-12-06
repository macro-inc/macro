---
pr: 5933
title: "fix(auth): read Cursor KMS key from process env"
date: 2026-08-25
area: "auth"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/config.rs"
  - "services/authentication_service/src/config/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): read Cursor KMS key from process env

[#5933](https://github.com/macro-inc/macro/pull/5933), merged 2026-08-25.

## Symptom

Saving a Cursor API key failed with a 404 and a browser CORS error.

## Root cause

New auth tasks failed at startup because `MacroConfig` ignored the process environment once the secrets JSON was present. The required KMS key ID was only in the container environment, leaving the older binary serving requests.

## Fix

`Config::cursor_api_key_kms_key_id` prefers a nonblank config value and falls back to `CursorApiKeyKmsKeyId::new()`. Startup still requires the key in one of those sources.

## How it was found

The running service's OpenAPI lacked the route, and the new tasks reported missing KMS configuration at startup.

## Prevention

`services/authentication_service/src/config/test.rs` covers config precedence, fallback, blank values, and missing values.

## Prior art

- [#5849](https://github.com/macro-inc/macro/pull/5849): added the API key route absent from the running service.

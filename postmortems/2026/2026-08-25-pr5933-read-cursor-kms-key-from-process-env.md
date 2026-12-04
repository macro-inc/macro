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
source: backfilled
---

# fix(auth): read Cursor KMS key from process env

[#5933](https://github.com/macro-inc/macro/pull/5933), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Re-read the key through `CursorApiKeyKmsKeyId::new()`, which falls back to process env the same way other env-var types do. Startup still fails if neither Doppler nor the container env has a non-blank value.

## How it was found

_not recorded_

## Prevention

- [x] Unit tests for config vs process-env resolution
- [ ] `cargo test -p authentication_service` for the config tests
- After deploy, `OPTIONS https://auth-service-dev.macro.com/cursor-api-key` should return CORS headers (and 401 without a cookie, not 404)



<div><a href="https://cursor.com/agents/bc-704c2be9-a24f-4e14-88fe-c251b6cc1934?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-704c2be9-a24f-4e14-88fe-c251b6cc1934&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

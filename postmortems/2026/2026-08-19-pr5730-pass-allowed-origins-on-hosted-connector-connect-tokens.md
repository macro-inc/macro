---
pr: 5730
title: "fix(integrations): pass allowed_origins on hosted connector consent tokens"
date: 2026-08-19
area: "integrations"
crates:
  - "document_cognition_service"
  - "src"
paths:
  - "services/document_cognition_service/src/config.rs"
  - "services/document_cognition_service/src/main.rs"
severity: user-facing
source: "written"
---

# fix(integrations): pass allowed_origins on hosted connector consent tokens

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#5730](https://github.com/macro-inc/macro/pull/5730), merged 2026-08-19.

## Symptom

The hosted connection UI refused to embed in development and production.

## Root cause

The connection token request in the retired connector’s `api.rs` omitted the allowed origins.

## Fix

Include `allowed_origins` in the token request when configured. Set environment-specific defaults in the document cognition service and allow a comma-separated override.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

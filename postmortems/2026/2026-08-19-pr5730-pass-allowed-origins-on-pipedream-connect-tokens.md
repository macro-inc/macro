---
pr: 5730
title: "fix(integrations): pass allowed_origins on pipedream connect tokens"
date: 2026-08-19
area: "integrations"
crates:
  - "document_cognition_service"
  - "pipedream_mcp"
  - "src"
paths:
  - "crates/pipedream_mcp/src/outbound/api.rs"
  - "services/document_cognition_service/src/config.rs"
  - "services/document_cognition_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(integrations): pass allowed_origins on pipedream connect tokens

[#5730](https://github.com/macro-inc/macro/pull/5730), merged 2026-08-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Mint Pipedream Connect tokens with allowed_origins (env-var override, app-origin defaults per environment) so the hosted Connect UI allows itself to be embedded on dev and prod instead of refusing to connect.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

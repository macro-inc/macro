---
pr: 4880
title: "fix(mcp): honor paid subscription roles"
date: 2026-07-15
area: "mcp"
crates:
  - "mcp_service"
  - "roles_and_permissions"
paths:
  - "Cargo.lock"
  - "crates/roles_and_permissions/src/domain/model.rs"
  - "crates/roles_and_permissions/src/domain/model/test.rs"
  - "services/mcp_service/Cargo.toml"
  - "services/mcp_service/src/context.rs"
  - "services/mcp_service/src/main.rs"
  - "services/mcp_service/src/tool_service.rs"
  - "services/mcp_service/src/tool_service/test.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): honor paid subscription roles

[#4880](https://github.com/macro-inc/macro/pull/4880), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes MACRO-2441 by authorizing MCP access from paid subscription roles so legacy paid tiers continue to expose tools after the AI permission collapse.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

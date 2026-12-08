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
source: enriched
---

# fix(mcp): honor paid subscription roles

[#4880](https://github.com/macro-inc/macro/pull/4880), merged 2026-07-15.

## Symptom

Legacy paid subscribers lost access to MCP tools after AI permissions were consolidated.

## Root cause

MCP authorization did not account for legacy paid subscription roles.

## Fix

Add `RoleId::is_paid_subscription` in `roles_and_permissions/src/domain/model.rs` and authorize MCP tools using paid subscription roles in `mcp_service/src/tool_service.rs`.

## How it was found

_not recorded_

## Prevention

Add paid-role classification coverage in `roles_and_permissions/src/domain/model/test.rs` and update tool-service tests in `mcp_service/src/tool_service/test.rs`.

## Prior art

None found.

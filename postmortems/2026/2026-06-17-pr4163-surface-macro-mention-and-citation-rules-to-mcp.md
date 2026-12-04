---
pr: 4163
title: "fix(mcp): surface Macro mention and citation rules to MCP clients"
date: 2026-06-17
area: "mcp"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/mcp_service/Cargo.toml"
  - "rust/cloud-storage/mcp_service/src/tool_service.rs"
  - "rust/cloud-storage/prompt/src/lib.rs"
  - "rust/cloud-storage/prompt/src/mentions.rs"
severity: user-facing
source: enriched
---

# fix(mcp): surface Macro mention and citation rules to MCP clients

[#4163](https://github.com/macro-inc/macro/pull/4163), merged 2026-06-17.

## Symptom

_not recorded_

## Root cause

The MCP service's instruction string omitted the shared mention and citation rules.

## Fix

Compose `MCP_INSTRUCTIONS` from the shared prompt sections and append them in `mcp_service/src/tool_service.rs`. Update the mention example in `prompt/src/mentions.rs` to use valid JSON quoting.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4124](https://github.com/macro-inc/macro/pull/4124): Added the channel-message mention syntax in the shared prompt now used by MCP.

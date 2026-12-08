---
pr: 7913
title: "fix(import): restore Notion and Linear tools in agent contexts"
date: 2026-10-12
area: "import"
crates:
  - "ai_tools"
  - "import"
  - "mcp_select"
  - "mcp_service"
  - "src"
paths:
  - "Cargo.lock"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/import/src/domain/service/prompts.rs"
  - "crates/import/src/domain/service/test.rs"
  - "crates/mcp_select/src/lib.rs"
  - "crates/mcp_select/src/test.rs"
  - "deny.toml"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "services/mcp_service/Cargo.toml"
  - "services/mcp_service/src/config.rs"
  - "services/mcp_service/src/context.rs"
severity: user-facing
source: "written"
---

# fix(import): restore Notion and Linear tools in agent contexts

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#7913](https://github.com/macro-inc/macro/pull/7913), merged 2026-10-12.

## Symptom

Import and tracking tools in the in-app agent and MCP server could report that import tracking was unavailable.

## Root cause

Both hosts exposed the tools without an import tool context. The page fetch fallback also skipped pages when the primary provider tool was unavailable.

## Fix

Build and pass the existing import service context from the shared AI tool composition when connector configuration is available, and wire it into MCP. Allow the provider fallback to read page blocks through available connectors.

## How it was found

_not recorded_

## Prevention

Update the fallback prompt test in `crates/import/src/domain/service/test.rs` and add native fallback coverage in `crates/mcp_select/src/test.rs`.

## Prior art

None found.

---
pr: 12334
title: "fix(agents): give ExecuteCode's acting_as the plain role enum"
date: 2026-11-28
area: "agents"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "ai_toolset"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/inbound/toolset.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/actor.rs"
  - "crates/ai_toolset/src/actor/test.rs"
  - "services/agent_harness_service/src/internal_mcp/test.rs"
  - "services/agent_harness_service/src/internal_mcp/test/acting_as.rs"
severity: user-facing
source: enriched
---

# fix(agents): give ExecuteCode's acting_as the plain role enum

[#12334](https://github.com/macro-inc/macro/pull/12334), merged 2026-11-28.

## Symptom

The first `ExecuteCode` attempt in some agent sessions failed with invalid MCP arguments because `acting_as` contained a user ID.

## Root cause

The derived `ToolActor` schema presented annotated `anyOf` variants, while native tools described `acting_as` with a plain role enum.

## Fix

`ToolActor` uses a shared plain requester/owner schema for native tools and `ExecuteCode`. Deserialization still accepts only the two roles and now explains that requirement without echoing the supplied value.

## How it was found

Production tool-call failures showed the model substituting the owner's identity for the role.

## Prevention

`ai_toolset/src/actor/test.rs` checks the schema, and `agent_harness_service/src/internal_mcp/test/acting_as.rs` covers listing, rejection, and both valid roles.

## Prior art

None found.

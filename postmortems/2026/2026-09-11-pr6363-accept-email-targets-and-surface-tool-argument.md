---
pr: 6363
title: "fix(ai-tools): accept email targets and surface tool argument errors"
date: 2026-09-11
area: "ai-tools"
crates:
  - "agent"
  - "ai_toolset"
  - "docs"
  - "properties"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/get-entity-properties.mdx"
  - "apps/docs/AI/mcp/tools/set-entity-property.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent/src/test/agent_loop/test_tool.rs"
  - "crates/ai_toolset/src/toolset/types.rs"
  - "crates/ai_toolset/src/toolset/types/test.rs"
  - "crates/properties/src/inbound/toolset/get_entity_properties.rs"
  - "crates/properties/src/inbound/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(ai-tools): accept email targets and surface tool argument errors

[#6363](https://github.com/macro-inc/macro/pull/6363), merged 2026-09-11.

## Symptom

An assistant could list email threads but repeatedly fail to apply tags to them.

## Root cause

`ListEntities` emitted `email`, while the property tool enums accepted `thread` and hid the rejected value behind a generic argument error.

## Fix

The property tool enums accept `email` and `email_thread` as aliases for `thread`. `ai_toolset` includes the deserialization detail in the argument error so a caller can identify the rejected field or value.

## How it was found

The PR body records inspecting tool calls after an inbox-tagging request repeatedly failed.

## Prevention

`properties/src/inbound/toolset/test.rs` covers the aliases, `ai_toolset/src/toolset/types/test.rs` checks the error detail, and `agent/src/test/agent_loop/test_tool.rs` checks the emitted argument error.

## Prior art

None found.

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
source: backfilled
---

# fix(ai-tools): accept email targets and surface tool argument errors

[#6363](https://github.com/macro-inc/macro/pull/6363), merged 2026-09-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two changes, one at each layer of the failure.

In the properties toolset, `ToolPropertyTargetEntityType::Thread` and `ToolEntityType::Thread` gain `#[serde(alias = "email", alias = "email_thread")]`. `thread` stays the canonical spelling in the schema so existing prompts and the `entity_ref` enum are unchanged; the alias just makes the spelling every listing and search tool already emits succeed. The enum's doc comment now says that tasks are targeted as `document` and email threads (type `email` in ListEntities and search results) as `thread`. That doc comment is the only description that reaches the schema: `entity_type` fields are a `$ref` to the enum, so schemars drops field-level descriptions, and documenting individual variants would turn the inline enum into a named `oneOf`. The generated tool types in `apps/web` and the docs tool reference pages are regenerated to match. The notification tool already used the same alias for its `EmailThread` variant, so this follows existing precedent.

In `ai_toolset`, `ToolSetError::Deserialization` now renders as `error deserializing tool call (possible hallucination): <serde detail>`. The in-app agent dispatches through `DynToolSetAdapter`, which turns this error's `Display` into the tool result the model reads, so the model now sees `unknown variant email, expected one of ...` and can fix the call. The MCP server already forwarded the inner serde error, so its behavior is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/agent_loop/test_tool.rs`

## Prior art

_not recorded_

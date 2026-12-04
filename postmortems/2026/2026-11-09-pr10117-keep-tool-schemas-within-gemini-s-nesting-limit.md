---
pr: 10117
title: "fix(ai-toolset): keep tool schemas within Gemini's nesting limit"
date: 2026-11-09
area: "ai-toolset"
crates:
  - "agent"
  - "ai_tools"
  - "ai_toolset"
  - "dynamic_ui"
paths:
  - "crates/agent/src/model/gemini/test.rs"
  - "crates/ai_tools/src/test.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/schema/error.rs"
  - "crates/ai_toolset/src/schema/generate.rs"
  - "crates/ai_toolset/src/schema/generate/test.rs"
  - "crates/ai_toolset/src/schema/mod.rs"
  - "crates/ai_toolset/src/schema/transform/flatten_any_of.rs"
  - "crates/ai_toolset/src/schema/transform/mod.rs"
  - "crates/ai_toolset/src/schema/validate.rs"
  - "crates/ai_toolset/src/schema/validate/depth.rs"
  - "crates/ai_toolset/src/schema/validate/depth/test.rs"
  - "crates/dynamic_ui/AGENTS.md"
  - "docs/guides/add-entity.md"
severity: user-facing
source: enriched
---

# fix(ai-toolset): keep tool schemas within Gemini's nesting limit

[#10117](https://github.com/macro-inc/macro/pull/10117), merged 2026-11-09.

## Symptom

Gemini returned a generic 400 when requests carried the chat toolset, including Home recommendations.

## Root cause

The typed `DisplayResults` schema exceeded Gemini's nesting limit when expanded with optional union wrappers.

## Fix

The shared schema generator normalizes optional unions and validates the resulting Gemini schema depth before sending it. The limit is documented in the toolset guide.

## How it was found

Request telemetry showed repeated fast 400 responses before any tool ran.

## Prevention

`crates/ai_toolset/src/schema/validate/depth/test.rs` tests the depth guard, and `crates/ai_tools/src/test.rs` checks the assembled tool schemas.

## Prior art

- [#9434](https://github.com/macro-inc/macro/pull/9434): introduced the typed result schema.
- [#9540](https://github.com/macro-inc/macro/pull/9540): removed an earlier Gemini schema rejection in the same tool.

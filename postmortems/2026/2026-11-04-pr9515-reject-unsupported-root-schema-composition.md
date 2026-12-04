---
pr: 9515
title: "fix(ai-tools): reject unsupported root schema composition"
date: 2026-11-04
area: "ai-tools"
crates:
  - "agent_code_mode"
  - "ai_toolset"
paths:
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/inbound/reviews/test.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/schema/error.rs"
  - "crates/ai_toolset/src/schema/generate.rs"
  - "crates/ai_toolset/src/schema/generate/test.rs"
  - "crates/ai_toolset/src/schema/validate.rs"
  - "crates/ai_toolset/src/schema/validate/test.rs"
severity: user-facing
source: enriched
---

# fix(ai-tools): reject unsupported root schema composition

[#9515](https://github.com/macro-inc/macro/pull/9515), merged 2026-11-04.

## Symptom

A tool provider could reject a request before running any tool.

## Root cause

The shared tool schema validator accepted root-level `oneOf`, `anyOf`, and `allOf` even though providers reject them at that level.

## Fix

`ai_toolset` rejects root composition and keeps supported nested alternatives. Tests construct the full review toolset through the same validation.

## How it was found

_not recorded_

## Prevention

`crates/ai_toolset/src/schema/generate/test.rs` and `validate/test.rs` cover composition, and `crates/agent_code_mode/src/inbound/reviews/test.rs` builds the review toolset.

## Prior art

None found.

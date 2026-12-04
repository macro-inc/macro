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
source: backfilled
---

# fix(ai-tools): reject unsupported root schema composition

[#9515](https://github.com/macro-inc/macro/pull/9515), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Tool schemas with root-level composition passed shared validation and caused provider requests to fail before any tool could run.

## Fix

- Reject `oneOf`, `anyOf`, and `allOf` at the tool input root while retaining supported nested unions.
- Cover each rejected keyword, generated flattened enums, and supported nested alternatives with regression tests.
- Build the complete review toolset during tests so its schemas pass the same shared validation as other tools.
- Document the schema constraint and review-toolset validation coverage.

[Agent session](https://macro.com/app/agent/ebc6b1f9-59ff-56fc-9957-11aa7db5e9d6)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

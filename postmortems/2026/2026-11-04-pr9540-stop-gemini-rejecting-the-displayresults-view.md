---
pr: 9540
title: "fix(dynamic-ui): stop Gemini rejecting the DisplayResults view schema"
date: 2026-11-04
area: "dynamic-ui"
crates:
  - "ai_tools"
  - "ai_toolset"
  - "dynamic_ui"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai_tools/src/test.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/schema/error.rs"
  - "crates/ai_toolset/src/schema/generate.rs"
  - "crates/ai_toolset/src/schema/generate/test.rs"
  - "crates/ai_toolset/src/schema/mod.rs"
  - "crates/ai_toolset/src/schema/validate.rs"
  - "crates/ai_toolset/src/schema/validate/ref_loop.rs"
  - "crates/ai_toolset/src/schema/validate/ref_loop/test.rs"
  - "crates/dynamic_ui/AGENTS.md"
  - "crates/dynamic_ui/src/query.rs"
  - "crates/dynamic_ui/src/snapshots/dynamic_ui__test__the_present_view_schema_is_pinned.snap"
  - "crates/dynamic_ui/src/test.rs"
  - "docs/guides/add-entity.md"
severity: user-facing
source: enriched
---

# fix(dynamic-ui): stop Gemini rejecting the DisplayResults view schema

[#9540](https://github.com/macro-inc/macro/pull/9540), merged 2026-11-04.

## Symptom

Gemini rejected chat and some agent requests with HTTP 400 before running the advertised tools.

## Root cause

The DisplayResults view schema recursed through required `Not.clause` fields, creating a required-field reference loop.

## Fix

The view schema breaks the required loop, and `crates/ai_toolset/src/schema/validate/ref_loop.rs` detects this class of invalid recursive input during schema generation. The toolset can advertise schemas that Gemini accepts.

## How it was found

Provider errors identified a required-field reference loop in the document filter schema.

## Prevention

`crates/ai_tools/src/test.rs` checks host toolsets for required reference loops. The `ai_toolset` validation tests and `dynamic_ui` schema snapshot cover the validator and generated view contract.

## Prior art

- [#9515](https://github.com/macro-inc/macro/pull/9515): Earlier generation-time check for unsupported tool schema composition.

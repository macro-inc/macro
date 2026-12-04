---
pr: 4289
title: "fix: remove unused strict transformers in tool schema generation"
date: 2026-06-23
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/lib.rs"
  - "rust/cloud-storage/ai_tools/src/search/search_service/content.rs"
  - "rust/cloud-storage/ai_tools/src/search/search_service/name.rs"
  - "rust/cloud-storage/ai_tools/src/test.rs"
  - "rust/cloud-storage/ai_toolset/src/lib.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/generate.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/generate/test.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/transform/additional_properties.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/transform/mod.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/transform/nullify_optional.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/transform/required.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/validate/mod.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/validate/strict.rs"
  - "rust/cloud-storage/ai_toolset/src/toolset/types.rs"
severity: user-facing
source: enriched
---

# fix: remove unused strict transformers in tool schema generation

[#4289](https://github.com/macro-inc/macro/pull/4289), merged 2026-06-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove the unused strict schema transformations and validator from `ai_toolset/src/schema/`. Keep the remaining transforms in `generate_validated_input_schema` and consolidate toolset coverage under `ai_tools/src/test.rs`.

## How it was found

_not recorded_

## Prevention

Build each exposed toolset and the frontend schemas in `ai_tools/src/test.rs` so invalid tool inputs fail during tests.

## Prior art

None found.

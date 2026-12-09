---
pr: 4641
title: "fix(tags): AI tool schema mismatches, doc routing, tag colors"
date: 2026-07-08
area: "tags"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/tool/ListEntities.tsx"
  - "js/app/packages/core/component/AI/component/tool/ListTags.tsx"
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/properties/src/inbound/toolset/get_entity_properties.rs"
  - "rust/cloud-storage/soup/src/inbound/toolset/list_entities.rs"
  - "rust/cloud-storage/soup/src/inbound/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(tags): AI tool schema mismatches, doc routing, tag colors

[#4641](https://github.com/macro-inc/macro/pull/4641), merged 2026-07-08.

## Symptom

GetEntityProperties and ListEntities could render as failed, and clicking a document result could open an unknown split.

## Root cause

The generated tool schemas required arrays that Rust omitted when empty. ListEntities document items also lacked the file type and subtype needed for block routing.

## Fix

`get_entity_properties.rs` and `list_entities.rs` default omitted arrays. ListEntities supplies file type and subtype, `ListEntities.tsx` routes from those fields, and `ListTags.tsx` renders each tag's color.

## How it was found

Live testing of the tool changes exposed schema parsing and routing failures.

## Prevention

`test_build_summary_with_items` in `rust/cloud-storage/soup/src/inbound/toolset/test.rs` updates fixtures with document types and a task subtype.

## Prior art

- [#4626](https://github.com/macro-inc/macro/pull/4626): introduced the tool changes that were exercised in live testing.

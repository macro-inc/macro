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
source: backfilled
---

# fix(tags): AI tool schema mismatches, doc routing, tag colors

[#4641](https://github.com/macro-inc/macro/pull/4641), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up fixes from live testing of #4626: `serde(default)` on the skip-serialized `options`/`tags` arrays so the generated tool schemas stop requiring keys the payload omits (GetEntityProperties and ListEntities responses failed frontend zod parsing and rendered as "Failed"), ListEntities documents now carry `fileType`/`subType` so the renderer opens tasks and typed documents instead of the dead `unknown` split, and ListTags renders tag colors via TagDot.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

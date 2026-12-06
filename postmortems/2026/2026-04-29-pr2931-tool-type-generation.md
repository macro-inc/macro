---
pr: 2931
title: "fix: tool type generation"
date: 2026-04-29
area: "repo"
crates: []
paths:
  - "bun.lock"
  - "js/app/package.json"
  - "js/app/packages/core/component/AI/component/tool/ListEntities.tsx"
  - "js/app/packages/core/component/AI/component/tool/SendEmail.tsx"
  - "js/app/packages/core/component/AI/component/tool/email/ChatCompose.tsx"
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/tool.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "js/app/scripts/generate-dcs-tools.ts"
  - "js/bun.lock"
  - "package.json"
  - "rust/cloud-storage/ai_tools/src/bin/gen_tool_schemas.rs"
  - "rust/cloud-storage/ai_tools/src/lib.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/generate.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/phantom_tool.rs"
  - "rust/cloud-storage/ai_toolset/src/toolset/tool_object/object.rs"
  - "rust/cloud-storage/ai_toolset/src/toolset/tool_object/tool_async.rs"
  - "rust/cloud-storage/ai_toolset/src/toolset/types.rs"
severity: user-facing
source: enriched
---

# fix: tool type generation

[#2931](https://github.com/macro-inc/macro/pull/2931), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

The frontend generator needed a workaround for JSON Schema reference siblings because
its resolver did not merge those keywords. The renderers also treated optional tool
fields as required.

## Fix

`rust/cloud-storage/ai_tools/src/bin/gen_tool_schemas.rs` emits a combined schema and
mangles collisions, and `ai_toolset/src/schema/generate.rs` normalizes reference
siblings. `js/app/scripts/generate-dcs-tools.ts` changes reference resolution. The
list-entities and send-email renderers handle missing sort or recipient fields.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

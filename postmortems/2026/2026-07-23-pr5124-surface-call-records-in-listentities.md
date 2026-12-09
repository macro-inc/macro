---
pr: 5124
title: "fix(calls): surface call records in ListEntities"
date: 2026-07-23
area: "calls"
crates:
  - "ai_tools"
  - "call"
  - "document_cognition_service"
  - "mcp_service"
  - "memory"
  - "soup"
  - "web"
paths:
  - "apps/web/scripts/generate-dcs-tools.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-entity-context-menu.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ListCallRecords.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/handler.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/normalizer.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/tool.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/call/src/inbound/toolset/list_call_records.rs"
  - "crates/call/src/inbound/toolset/mod.rs"
  - "crates/call/src/inbound/toolset/read_call_record.rs"
  - "crates/call/src/inbound/toolset/test.rs"
  - "crates/memory/src/context.rs"
  - "crates/soup/src/domain/service/tests.rs"
  - "services/document_cognition_service/src/api/context/test.rs"
  - "services/document_cognition_service/src/main.rs"
  - "services/mcp_service/src/context.rs"
severity: user-facing
source: enriched
---

# fix(calls): surface call records in ListEntities

[#5124](https://github.com/macro-inc/macro/pull/5124), merged 2026-07-23.

## Symptom

ListEntities did not return call records, including when filtering by call tags or properties.

## Root cause

The AI-tools Soup service was constructed with a no-op call query service.

## Fix

Soup composition roots use `CallRecordQueryServiceImpl`, and the redundant ListCallRecords tool is removed. `generate-dcs-tools.ts` also strips optional schema defaults that made generated tool inputs required.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

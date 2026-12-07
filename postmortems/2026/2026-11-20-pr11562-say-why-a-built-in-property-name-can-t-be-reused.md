---
pr: 11562
title: "fix(properties): say why a built-in property name can't be reused"
date: 2026-11-20
area: "properties"
crates:
  - "agent_trigger"
  - "properties"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/modal/CreatePropertyModal.test.tsx"
  - "apps/web/src/features/property/component/modal/CreatePropertyModal.tsx"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/utils/builtInSuggestion.test.ts"
  - "apps/web/src/features/property/utils/builtInSuggestion.ts"
  - "apps/web/src/features/property/utils/errorHandling.ts"
  - "apps/web/src/lib/queries/properties/definitions.ts"
  - "apps/web/src/lib/service-clients/service-properties/client.ts"
  - "apps/web/src/lib/service-clients/service-properties/openapi.json"
  - "crates/agent_trigger/src/domain/project_assignment.rs"
  - "crates/properties/AGENTS.md"
  - "crates/properties/src/domain/error.rs"
  - "crates/properties/src/domain/service_impl.rs"
  - "crates/properties/src/domain/test.rs"
  - "crates/properties/src/inbound/axum_router.rs"
  - "crates/properties/src/inbound/axum_router/definitions.rs"
  - "crates/properties/src/inbound/axum_router/test.rs"
  - "docs/agent-guide/documents.md"
  - "packages/sdk/generated/properties/types.gen.ts"
  - "packages/sdk/specs/properties.json"
severity: user-facing
source: enriched
---

# fix(properties): say why a built-in property name can't be reused

[#11562](https://github.com/macro-inc/macro/pull/11562), merged 2026-11-20.

## Symptom

Creating a property with a reserved built-in name returned HTTP 500 and showed a generic error.

## Root cause

The database trigger raised an unclassified exception, and the create dialog did not compare the typed name with system definitions.

## Fix

Return a reserved-name conflict from the properties service. In `CreatePropertyModal.tsx`, compare the whole name case-insensitively and show the same explanation for local validation and server rejection.

## How it was found

_not recorded_

## Prevention

`CreatePropertyModal.test.tsx`, `builtInSuggestion.test.ts`, and the properties crate's `domain/test.rs` and `inbound/axum_router/test.rs` cover reserved-name detection and response.

## Prior art

None found.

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
source: backfilled
---

# fix(properties): say why a built-in property name can't be reused

[#11562](https://github.com/macro-inc/macro/pull/11562), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Built-in property names (Status, Owner, Contacts and the other seventeen) are reserved: a database trigger refuses a user or team property that reuses one, whatever its case. The trigger raises a bare exception, so the create endpoint answered 500 and the Create property dialog showed "Unable to create property" with no reason. The dialog could not warn first either, because it never compared the name with the built-in ones. In the task composer this is easy to hit: Companies and Contacts are kept out of its property list, so searching "Contacts" there offers only `Create property "Contacts"`.

## Fix

- **Service** (`crates/properties`): `create_property_definition` compares the name with the built-in names before the insert, the way the trigger does (the whole name, ignoring case), and returns a new `PropertiesErr::ReservedName`. The endpoint answers 409 with a sentence that names the built-in property. The trigger stays as the backstop.
- **Create property dialog**: it reads the built-in definitions and, when the typed name is one of theirs, says so under the name field and disables **Create**. **Use <name>** appears when that built-in property applies to the entity being edited, which the dialog learns from the same list narrowed to the entity type. If the list has not loaded and the request goes out anyway, the 409 shows the same sentence in place of the generic error, and the generic toast is skipped.
- **Property editor**: it passes the create dialog the entity type its selected entities share, so the dialog can tell where a built-in property applies. A draft host already supplies the type through its properties context.
- **Docs and generated specs**: the 409 on the create endpoint, the property guides and the agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/component/modal/CreatePropertyModal.test.tsx`
- `apps/web/src/features/property/utils/builtInSuggestion.test.ts`

## Prior art

_not recorded_

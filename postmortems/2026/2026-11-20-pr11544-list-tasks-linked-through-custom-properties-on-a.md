---
pr: 11544
title: "fix(crm): list tasks linked through custom properties on a record"
date: 2026-11-20
area: "crm"
crates:
  - "graphql_soup_filter_input"
  - "item_filters"
  - "macro_db_client"
  - "sdk"
  - "soup"
  - "web"
paths:
  - ".agents/skills/query-review/table-sizes.md"
  - ".sqlx/query-d3e37819479687159b0cec58627d80eb8be15f5f36590a2bf7a7505c6031cab3.json"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/util/taskComposerProperties.test.ts"
  - "apps/web/src/features/block-md/util/taskComposerProperties.ts"
  - "apps/web/src/features/crm/queries/record-items.ts"
  - "apps/web/src/features/crm/record-tasks-adapter.tsx"
  - "apps/web/src/features/entity/index.ts"
  - "apps/web/src/features/entity/utils/task-properties.ts"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/modal/CreatePropertyModal.tsx"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/utils/builtInSuggestion.test.ts"
  - "apps/web/src/features/property/utils/builtInSuggestion.ts"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "apps/web/src/features/task-composer/views/shared/task-composer-parts.tsx"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.test.ts"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.ts"
  - "apps/web/src/lib/queries/properties/entity.test.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
  - "apps/web/src/lib/queries/soup/crm-association.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/item_filters/src/ast/crm_association.rs"
  - "crates/item_filters/src/ast/document.rs"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261119222316_crm_record_references_gin.down.sql"
  - "crates/macro_db_client/migrations/20261119222316_crm_record_references_gin.up.sql"
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/domain/models.rs"
  - "crates/soup/src/domain/ports.rs"
  - "crates/soup/src/domain/service/crm_association.rs"
  - "crates/soup/src/domain/service/tests/crm_association.rs"
  - "crates/soup/src/inbound/axum_router.rs"
  - "crates/soup/src/outbound/pg_soup_repo.rs"
  - "crates/soup/src/outbound/pg_soup_repo/crm_association.rs"
  - "crates/soup/src/outbound/pg_soup_repo/crm_association/test.rs"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/tasks.md"
  - "packages/sdk/specs/storage.json"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(crm): list tasks linked through custom properties on a record

[#11544](https://github.com/macro-inc/macro/pull/11544), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A CRM record's Tasks tab lists the tasks associated with the record. It read the built-in Companies and Contacts properties and references only, so a task linked to a contact through a property someone had created themselves (an entity property named "Contact", say) showed its contact on the task and was missing from the contact's record.

That look-alike property is easy to create by accident. The task composer keeps Companies and Contacts behind its Customer / Contact pill, so searching "contact" under Add property there offers only `Create property "contact"`.

## Fix

```
record Tasks tab ── crmAssociation ──▶ Soup: authorize the record, expand a company to its contacts
                                              │ company ids, contact ids
                                              ▼  one statement, 15 s statement timeout
                     property_edges(ids, custom_task_properties)
                       ├─ Companies property       idx_ep_companies_value_gin
                       ├─ Contacts property        idx_ep_contacts_value_gin
                       ├─ database row cells       idx_ep_database_row_references_gin
                       └─ task custom properties   idx_ep_crm_record_references_gin   ← new
                                              │ entity ids
                                              ▼
                     each source query restricted to those ids, then its own access check
```

The new arm starts from each requested record and probes a new partial GIN index for values holding `{entity_type, entity_id}`. It keeps tasks only, and keeps a value only when its definition is a custom entity definition, one a team or a person owns. A company scope already passes the company and its contacts, so a task that names one of the company's contacts lists on the company, the same rule as the built-in properties.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`
- `apps/web/src/features/block-md/util/taskComposerProperties.test.ts`
- `apps/web/src/features/property/utils/builtInSuggestion.test.ts`
- `apps/web/src/features/tasks-view/queries/use-tasks-query.test.ts`
- `apps/web/src/lib/queries/properties/entity.test.tsx`
- `crates/soup/src/domain/service/tests/crm_association.rs`

## Prior art

_not recorded_

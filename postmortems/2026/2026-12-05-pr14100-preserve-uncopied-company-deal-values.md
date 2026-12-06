---
pr: 14100
title: "fix(crm): preserve uncopied company deal values"
date: 2026-12-05
area: "crm"
crates:
  - "crm"
  - "properties"
  - "macro_db_client"
  - "web"
  - "docs"
  - "sdk"
paths:
  - ".sqlx/query-0379b0bbcc26f3d3cfe9fee7c82555636d546492000f7e676e5adf4095c566f8.json"
  - ".sqlx/query-08a385e854c22d07a0de96e257043b72ec9a1c85517ed0d223c33fadc17a0cca.json"
  - ".sqlx/query-a6ba3d44dcf5e726295ce5953857a138c77d5f5614cc40f5ffe4bd468bae09f0.json"
  - ".sqlx/query-ac5d961b4bfddd888f2980c6c3a9a2c14ea2652904a5549b0b91547b2ed7e824.json"
  - "apps/docs/concepts/properties.mdx"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/company-visibility.test.ts"
  - "apps/web/src/features/crm/queries/visibility-refresh.test.ts"
  - "apps/web/src/features/crm/queries/visibility-refresh.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/property/utils/builtInSuggestion.test.ts"
  - "apps/web/src/features/property/utils/company-deal-fields.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-visibility.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-visibility.ts"
  - "crates/crm/AGENTS.md"
  - "crates/crm/SALES_BACKFILL.md"
  - "crates/crm/src/domain/companies_repo.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/inbound/toolset/get_company.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/tests/company_deal_copy.rs"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261205012340_copy_remaining_company_deal_values.sql"
  - "crates/macro_db_client/migrations/20261205013523_retry_visible_company_deal_copies.sql"
  - "crates/properties/AGENTS.md"
  - "crates/properties/src/domain/ports.rs"
  - "crates/properties/src/domain/service_impl.rs"
  - "crates/properties/src/domain/service_impl/helpers.rs"
  - "crates/properties/src/domain/test.rs"
  - "crates/properties/src/domain/test/company_deal_fields.rs"
  - "crates/properties/src/inbound/toolset/get_entity_properties.rs"
  - "crates/properties/src/inbound/toolset/set_entity_property.rs"
  - "crates/properties/src/outbound.rs"
  - "crates/properties/src/outbound/company_deal_copies.rs"
  - "crates/properties/src/outbound/properties_pg_repo.rs"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/databases.md"
  - "packages/sdk/src/entities/crm/company.ts"
  - "packages/sdk/src/entities/crm/namespace.ts"
severity: user-facing
source: written
---

# fix(crm): preserve uncopied company deal values

## Symptom

Archived companies lost access to their legacy deal fields, including after
restore. A team's own single-select Deal Stage on a contact or task also
vanished from ordinary property reads and rejected otherwise valid edits.

## Root cause

Read removal assumed the additive copy had covered every company, although it
skipped archived/locked companies and could precede late legacy writes. A
name/type predicate also treated unrelated definitions as retired. The write
guard applied company retirement to every entity type rather than checking the
resolved storage target or authorized receipt.

## Fix

Keep uncopied values readable under existing entity access. Copy an archived
deal only during transactional restore, and retry visible values in bounded,
committed batches. Hide only matching ledger snapshots and use recorded
retirement ids for company catalogs; other entity values remain readable.
Apply the legacy write freeze only to Company targets; preserve ordinary
single-select set/clear and option-delta validation for tasks and contacts.
Refresh the restored record's property and pipeline caches, draining pre-write
GraphQL requests before the final read. Disable edit/remove controls for frozen
legacy fields. Recheck existing entries' company references under their cell
locks before recording coverage, hold pipeline lifecycle and team grants stable
through that acknowledgement, and drain all restore refresh work before
reporting a failed read. Fence pipeline/grant probes behind the requested record
keys so stale statistics cannot multiply reference reads across a team's pipelines.

## How it was found

Full diff review, read-only dev reproduction, and failing data/service regressions.

## Prevention

Regressions cover uncopied reads, same-name custom selects, restore idempotence,
late source changes without overwriting pipeline edits, restore rollback,
concurrent entry reference edits, pipeline trash/unsharing, refresh failures,
and pending-read/session races. Write regressions exercise genuine task storage
resolution and contact targets: set/clear succeed, option APIs retain normal
single-select validation, and Company mutations remain refused.
Database review checks narrowed restore plans with stale and fresh statistics.

## Prior art

- [#13374](https://github.com/macro-inc/macro/pull/13374): additive copies defer locked/late values; keeping storage alone does not preserve the read surface.
- [#13448](https://github.com/macro-inc/macro/pull/13448): retirement must prove replacement coverage before suppressing reads.
- [#6273](https://github.com/macro-inc/macro/pull/6273): preserve stable stage identities through custom mappings.
- Existing `check_value_removal` scopes retirement to Company; task receipts resolve through document subtypes. Keep option-delta APIs restricted to multi-select fields.
- [#6270](https://github.com/macro-inc/macro/pull/6270): bulk and individual property reads must agree.

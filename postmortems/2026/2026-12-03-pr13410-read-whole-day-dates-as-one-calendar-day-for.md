---
pr: 13410
title: "fix(tasks): read whole-day dates as one calendar day for every viewer"
date: 2026-12-03
area: "tasks"
crates:
  - "ai_tools"
  - "call"
  - "complete_graph"
  - "document_storage_service"
  - "email"
  - "filter_ast"
  - "frecency"
  - "graphql_common"
  - "graphql_initiative"
  - "graphql_properties"
  - "graphql_soup"
  - "graphql_soup_filter_input"
  - "import"
  - "initiative"
  - "item_filter_index"
  - "item_filters"
  - "models_grouping"
  - "models_properties"
  - "project_templates"
  - "properties"
  - "soup"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/call/src/outbound/pg_call_repo/property_clauses/test.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "crates/filter_ast/src/lib.rs"
  - "crates/frecency/src/outbound/postgres/dynamic_tests.rs"
  - "crates/graphql_common/src/property_filter.rs"
  - "crates/graphql_initiative/src/inputs/test.rs"
  - "crates/graphql_properties/AGENTS.md"
  - "crates/graphql_properties/Cargo.toml"
  - "crates/graphql_properties/src/mutations.rs"
  - "crates/graphql_soup/AGENTS.md"
  - "crates/graphql_soup/Cargo.toml"
  - "crates/graphql_soup/src/inputs.rs"
  - "crates/graphql_soup/src/inputs/date_ranges.rs"
  - "crates/graphql_soup/src/inputs/tests.rs"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/graphql_soup_filter_input/src/test.rs"
  - "crates/import/src/outbound/document_properties.rs"
  - "crates/initiative/src/domain/service/test/initial_properties.rs"
  - "crates/item_filter_index/src/test.rs"
  - "crates/item_filters/AGENTS.md"
  - "crates/item_filters/src/ast.rs"
  - "crates/item_filters/src/ast/properties.rs"
  - "crates/item_filters/src/ast/tests.rs"
  - "crates/models_grouping/Cargo.toml"
  - "crates/models_grouping/src/field.rs"
  - "crates/models_grouping/src/property_date_ranges.rs"
  - "crates/models_grouping/src/property_date_ranges/test.rs"
  - "crates/models_properties/Cargo.toml"
  - "crates/models_properties/src/api/requests.rs"
  - "crates/models_properties/src/service/property_value.rs"
  - "crates/models_properties/src/shared/date_value.rs"
  - "crates/models_properties/src/shared/date_value/test.rs"
  - "crates/project_templates/src/application.rs"
  - "crates/project_templates/src/capture.rs"
  - "crates/properties/AGENTS.md"
  - "crates/properties/Cargo.toml"
  - "crates/properties/src/domain/service_impl.rs"
  - "crates/properties/src/domain/service_impl/start_and_due.rs"
  - "crates/properties/src/domain/test/start_and_due.rs"
  - "crates/properties/src/inbound/toolset/set_entity_property.rs"
  - "crates/soup/AGENTS.md"
  - "crates/soup/Cargo.toml"
  - "crates/soup/src/domain/models.rs"
  - "crates/soup/src/domain/models/grouping/query.rs"
  - "crates/soup/src/domain/models/sort.rs"
  - "crates/soup/src/inbound/axum_router.rs"
  - "crates/soup/src/inbound/axum_router/tests.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/document_ids/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/initiative.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/test/counted_grants.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/test/property_sort.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/test/property_sort/whole_days.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping.rs"
  - "services/document_storage_service/src/service/project_templates.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(tasks): read whole-day dates as one calendar day for every viewer

[#13410](https://github.com/macro-inc/macro/pull/13410), merged 2026-12-03.

## Symptom

Whole-day task and project dates could fall on the previous day in Soup filters, sorts, and groups west of UTC. A timed start on the same calendar day could also be adjusted incorrectly.

## Root cause

Date readers and the start/due rule compared a UTC-midnight date sentinel as a literal instant against local calendar boundaries.

## Fix

The GraphQL Soup inputs pass the viewer's IANA zone through the date filters, property sorts, and groups. Date comparisons interpret the whole-day sentinel in that zone, and property writes can use the zone for start/due ordering.

## How it was found

_not recorded_

## Prevention

`models_properties/src/shared/date_value/test.rs`, `models_grouping/src/property_date_ranges/test.rs`, and the Soup dynamic query tests cover whole-day comparison and grouping.

## Prior art

None found.

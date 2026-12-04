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
source: backfilled
---

# fix(tasks): read whole-day dates as one calendar day for every viewer

[#13410](https://github.com/macro-inc/macro/pull/13410), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A task or project date without a time stands for a calendar day. Agents, the SDK and tracker imports mostly store it as 00:00 UTC of that day, the convention database date cells use; the web will too, in a follow-up behind a flag.

The server compared that instant with the viewer's local day boundaries. For anyone west of UTC, a whole day fell on the previous day in:
- Soup filters ("due today", "overdue")
- property sorts
- date-range groups

The start-on-or-before-due rule had the same problem: it moved a timed start on a whole day's due date back to the due date, because 15:00 in Los Angeles is later than 00:00 UTC.

## Fix

The precedent is database date cells. A date without a time held at 00:00 UTC is that calendar day for every viewer; every other value keeps its instant.

The viewer's zone travels on what reads dates, rather than as a parameter threaded through every SQL builder:

```
soup / groupSoup(timeZone)                    setEntityProperty(timeZone)
        │ read_whole_days_in, every page               │
        ├─ DateRange.whole_days_in   (filters)          ▼
        ├─ DynamicSort::Property     (sort)       SetPropertyValue::Date.time_zone
        └─ PropertyDateRanges        (groups)          │
                    │                                  ▼
                    ▼                           starts_after: compare
        property_date_expression: a whole day   DateValue::day_in(zone) when
        at 00:00 UTC → that day's midnight      either side is a whole day
        in the zone; anything else → instant
```

A filter is rendered by several builders:
- the flat and grouped queries
- the `source_items` feed
- candidate gates

Carrying the zone on the literal reaches all of them identically. The cursor does not keep the zone, so continuations send it again, as they do `sortDirection`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email/src/outbound/email_pg_repo/dynamic/tests.rs`
- `crates/graphql_soup/src/inputs/tests.rs`
- `crates/item_filters/src/ast/tests.rs`
- `crates/soup/src/inbound/axum_router/tests.rs`
- `crates/soup/src/outbound/pg_soup_repo/expanded/tests.rs`

## Prior art

_not recorded_

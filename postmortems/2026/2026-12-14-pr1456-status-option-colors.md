---
pr: 1456
title: "fix(statuses): show a status's own color everywhere it is drawn"
date: 2026-12-14
area: "statuses"
crates:
  - "apps/web"
  - "packages/sdk"
  - "crates/types/models/soup_property"
  - "crates/clients/services/document_storage_rpc"
  - "crates/graphql/soup_sync_stream"
paths:
  - "Cargo.lock"
  - "apps/web/src/components/gantt/gantt-sidebar.tsx"
  - "apps/web/src/features/activity/queries/property-value.test.ts"
  - "apps/web/src/features/activity/queries/property-value.ts"
  - "apps/web/src/features/entity/extractors-property/property-helpers.test.ts"
  - "apps/web/src/features/entity/extractors-property/property-helpers.ts"
  - "apps/web/src/features/next-soup/soup-view/section-header.tsx"
  - "apps/web/src/features/next-soup/soup-view/sort-options.test.ts"
  - "apps/web/src/features/next-soup/soup-view/views/tasks/task-group-header.tsx"
  - "apps/web/src/features/projects/views/projects-gantt.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyValueIcon.tsx"
  - "apps/web/src/features/property/core/task-dependencies.test.ts"
  - "apps/web/src/features/property/core/task-dependencies.ts"
  - "apps/web/src/features/property/utils/task-status-color.test.ts"
  - "apps/web/src/features/property/utils/task-status.ts"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGroupHeader.tsx"
  - "apps/web/src/features/tasks-view/views/task-gantt-view.tsx"
  - "apps/web/src/lib/core/component/ItemPreview.tsx"
  - "apps/web/src/lib/core/component/TaskStatusIcon.tsx"
  - "apps/web/src/lib/queries/properties/graphql-optimistic.test.ts"
  - "apps/web/src/lib/queries/properties/graphql-optimistic.ts"
  - "apps/web/src/lib/queries/soup/graphql/record-fields.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/record-fields.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/soupProperty.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/soupSelectedOption.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupProperty.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/soupSelectedOption.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/history.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/clients/services/document_storage_rpc/proto/document_storage/v1/internal.proto"
  - "crates/clients/services/document_storage_rpc/src/convert/properties.rs"
  - "crates/clients/services/document_storage_rpc/src/test.rs"
  - "crates/databases/database_sql/database_sql_runner/core/src/row_source/test.rs"
  - "crates/databases/database_sql/database_sql_runner/core/src/test_support.rs"
  - "crates/graphql/soup_sync_stream/src/catalog/test/client_queries.json"
  - "crates/search/search_service/inbound/src/api/search/document/test.rs"
  - "crates/search/soup/soup/inbound/src/toolset/test.rs"
  - "crates/types/models/soup_property/Cargo.toml"
  - "crates/types/models/soup_property/src/lib.rs"
  - "crates/types/models/soup_property/src/test.rs"
  - "docs/agent-guide/tasks.md"
  - "packages/sdk/generated/search/index.ts"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: written
---
# Status colors set in Settings did not show

## Symptom

A Status recolored in Settings > Tasks, or a custom Status given a color, kept
its category's color in task rows, menus, group headers, the board, previews,
search results and activity. Renamed labels showed; colors did not.

## Root cause

Colors arrived with [#1361](https://github.com/macro-inc/macro-internal/pull/1361),
on statuses that became catalog options with
[#975](https://github.com/macro-inc/macro-internal/pull/975) and
[#1323](https://github.com/macro-inc/macro-internal/pull/1323). Only the
settings page read an option's `color`:

- `TaskStatusIcon` colored itself from fixed per-category classes.
- The soup and history GraphQL documents never selected `color` on a value's
  selected options, and the web `SelectedOption` type had no field for it.
- Group-header tints were keyed by system status.
- Callers that pass only an option id drew no icon for a catalog's own status.
- The search response's `SoupProperty` dropped every selected option, so search
  results lacked the category as well as the color.

## Fix

Selected options carry `color` on every read the app draws a Status from, the
search response included. The icon, previews, group-header tints and activity
pills use the option's own color and fall back to the category color.

## How it was found

A user report that recolored statuses kept their old colors, then tracing each
place a Status is drawn back to the read it comes from.

## Prevention

Tests cover the color mapping and each data path: the soup mapper, the soup
property builder, dependency states, optimistic writes, activity pills, the
search adapter, the `SoupProperty` conversion and the document storage RPC
round trip.

## Prior art

- [#1316](https://github.com/macro-inc/macro-internal/pull/1316) restored the
  built-in Status icons in `PropertyValueIcon`; a different cause in the same
  component.

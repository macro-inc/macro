---
pr: 3264
title: "fix(soup): optimistically populate new folder + children after bulk upload"
date: 2026-05-13
area: "soup"
crates: []
paths:
  - "js/app/packages/app/util/handleFileUpload.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.test.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
  - "js/app/packages/service-clients/service-search/generated/models/projectFilters.ts"
  - "js/app/packages/service-clients/service-search/openapi.json"
  - "js/app/packages/service-clients/service-storage/generated/schemas/projectFilters.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
  - "rust/cloud-storage/frecency/src/outbound/postgres/dynamic.rs"
  - "rust/cloud-storage/frecency/src/outbound/postgres/dynamic_tests.rs"
  - "rust/cloud-storage/item_filters/src/ast/project.rs"
  - "rust/cloud-storage/item_filters/src/lib.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: backfilled
---

# fix(soup): optimistically populate new folder + children after bulk upload

[#3264](https://github.com/macro-inc/macro/pull/3264), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adds an `include_root` flag to `ProjectFilters` so a soup query for `project_ids: [X]` can optionally include X itself in addition to its children. `refetchSoupEntity` exposes it via an `includeRoot` option and `handleFileUpload` passes `true` after a bulk folder upload so the newly created root project + its children land in the soup cache without needing a refresh. `refetchSoupEntity` also now inserts every returned item instead of only the first.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/soup/normalized-cache/operations.test.ts`
- `rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs`

## Prior art

_not recorded_

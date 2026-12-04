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
source: enriched
---

# fix(soup): optimistically populate new folder + children after bulk upload

[#3264](https://github.com/macro-inc/macro/pull/3264), merged 2026-05-13.

## Symptom

After a bulk folder upload, the new root folder and its children could be missing from the cached list until refresh.

## Root cause

The project filter fetched the project's children without the project itself, and `refetchSoupEntity` cached only the first returned item.

## Fix

Add `include_root` support to the project filters and pass it from `app/util/handleFileUpload.ts`. Update `refetchSoupEntity` in `normalized-cache/operations.ts` to cache every returned item.

## How it was found

_not recorded_

## Prevention

Update normalized cache tests in `operations.test.ts` and project filter query tests in the frecency and list Postgres adapters.

## Prior art

- [#3261](https://github.com/macro-inc/macro/pull/3261): Earlier bulk-folder upload fix added the created folder to view history for mentions.

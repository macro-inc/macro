---
pr: 3079
title: "fix: sanitize title branch name construction to match GitHub support on backend"
date: 2026-05-05
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-copy-branch-name-action.ts"
  - "js/app/packages/block-md/component/DispatchAgentMenu.tsx"
  - "js/app/packages/block-md/component/TopBar.tsx"
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/core/util/branchName.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/branchNameResponse.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
  - "rust/cloud-storage/document_storage_service/src/api/swagger.rs"
  - "rust/cloud-storage/documents/src/domain.rs"
  - "rust/cloud-storage/documents/src/domain/branch_name.rs"
  - "rust/cloud-storage/documents/src/domain/branch_name/test.rs"
  - "rust/cloud-storage/documents/src/inbound/axum_router.rs"
  - "rust/cloud-storage/documents/src/inbound/axum_router/get_branch_name.rs"
  - "rust/cloud-storage/documents/src/inbound/toolset/read_metadata.rs"
  - "rust/cloud-storage/documents/src/inbound/toolset/read_metadata/test.rs"
severity: user-facing
source: enriched
---

# fix: sanitize title branch name construction to match GitHub support on backend

[#3079](https://github.com/macro-inc/macro/pull/3079), merged 2026-05-05.

## Symptom

Copy Branch Name and agent dispatch could give different branch names for the same document.

## Root cause

The separate builders in `core/util/branchName.ts` and `DispatchAgentMenu.tsx` placed the task ID differently and used different truncation rules.

## Fix

Add a document branch-name endpoint backed by `documents/src/domain/branch_name.rs`. Use its canonical sanitized and length-limited name in clipboard actions and the agent dispatch prompt.

## How it was found

_not recorded_

## Prevention

`documents/src/domain/branch_name/test.rs` covers character cleanup, separator handling, suffix-only fallback, the length cap, and truncation at a hyphen boundary.

## Prior art

None found.

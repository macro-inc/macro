---
pr: 772
title: "fix (ai): update search service client to match api return type"
date: 2026-01-05
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/core/component/AI/component/tool/UnifiedSearch.tsx"
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/ai_tools/src/search/unified.rs"
  - "rust/cloud-storage/document_cognition_service/schemas/tools.json"
  - "rust/cloud-storage/document_sub_type/Cargo.toml"
  - "rust/cloud-storage/document_sub_type/src/lib.rs"
  - "rust/cloud-storage/models_search/src/channel.rs"
  - "rust/cloud-storage/models_search/src/chat.rs"
  - "rust/cloud-storage/models_search/src/document.rs"
  - "rust/cloud-storage/models_search/src/email.rs"
  - "rust/cloud-storage/models_search/src/project.rs"
  - "rust/cloud-storage/models_search/src/simple.rs"
  - "rust/cloud-storage/models_search/src/unified.rs"
  - "rust/cloud-storage/search_service_client/src/search_unified.rs"
severity: user-facing
source: backfilled
---

# fix (ai): update search service client to match api return type

[#772](https://github.com/macro-inc/macro/pull/772), merged 2026-01-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **rightbar icon**
- **fix: update search service client**
- **regen types + fix frontend**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

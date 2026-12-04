---
pr: 3513
title: "fix(ai): Email tool improvements"
date: 2026-05-26
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/tool/ListLabels.tsx"
  - "js/app/packages/core/component/AI/component/tool/handler.tsx"
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/tool.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "js/app/scripts/generate-dcs-tools.ts"
  - "rust/cloud-storage/email/Cargo.toml"
  - "rust/cloud-storage/email/src/inbound/toolset/list_labels.rs"
  - "rust/cloud-storage/email/src/inbound/toolset/mod.rs"
  - "rust/cloud-storage/email/src/inbound/toolset/update_thread_labels.rs"
  - "rust/cloud-storage/soup/src/inbound/toolset/list_entities.rs"
  - "rust/cloud-storage/soup/src/inbound/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(ai): Email tool improvements

[#3513](https://github.com/macro-inc/macro/pull/3513), merged 2026-05-26.

## Symptom

The assistant could not list email labels, used the wrong mailbox view for signal email, and defaulted to a different Soup ordering from the app.

## Root cause

`ListLabels` was absent from the email toolset. `ListEntities` defaulted to recently viewed and its schema lacked the inbox-plus-signal guidance.

## Fix

`email/src/inbound/toolset/mod.rs` registers `ListLabels`, and the frontend adds a matching tool renderer. The label tools describe the supported thread operations, while `soup/src/inbound/toolset/list_entities.rs` defaults to recently updated and specifies the signal email settings.

## How it was found

The PR body records manual testing of the email label operations.

## Prevention

`rust/cloud-storage/soup/src/inbound/toolset/test.rs` updates `test_default_values` for the sort default. `js/app/scripts/generate-dcs-tools.ts` emits a type alias for empty interfaces to satisfy linting.

## Prior art

None found.

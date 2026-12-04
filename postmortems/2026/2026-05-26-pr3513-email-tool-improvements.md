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
source: backfilled
---

# fix(ai): Email tool improvements

[#3513](https://github.com/macro-inc/macro/pull/3513), merged 2026-05-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Updating soup ai tool to sort by updated_at by default, to match FE (ehayes approved)

Wiring up ListLabels tool because for some reason it wasn't made available to the AI.

Adding good instructions to ListLabels and UpdateThreadLabels tools so AI realizes it can perform all types of operations with them, instead of us needing to make separate tools for each (tested and it works perfectly)

Added fix for asking for signal emails had buddy using the "important" inbox when it should be using "inbox"

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

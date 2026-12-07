---
pr: 3728
title: "fix: agent tools env"
date: 2026-06-02
area: "repo"
crates: []
paths:
  - "infra/packages/shared/src/ai_tools.ts"
  - "rust/cloud-storage/ai_tools/src/build_context.rs"
  - "rust/cloud-storage/document_cognition_service/src/config.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
  - "rust/cloud-storage/mcp_service/src/context.rs"
severity: user-facing
source: enriched
---

# fix: agent tools env

[#3728](https://github.com/macro-inc/macro/pull/3728), merged 2026-06-02.

## Symptom

_not recorded_

## Root cause

Storage client initialization used the internal API secret setting for document storage authentication.

## Fix

Provision the document storage auth setting through `ai_tools.ts`. Read it in `ai_tools/src/build_context.rs` and pass it to the document storage clients in the document cognition and MCP services.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 314
title: "fix(ai): read tool overflowing context"
date: 2025-11-24
area: "ai"
crates: []
paths:
  - ".gitignore"
  - "js/app/packages/core/component/AI/component/debug/mockData.ts"
  - "js/app/packages/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-cognition/generated/tools/types.ts"
  - "js/app/scripts/generate-dcs-tools.ts"
  - "rust/cloud-storage/ai_tools/src/read.rs"
  - "rust/cloud-storage/document_cognition_service/schemas/tools.json"
  - "rust/cloud-storage/document_cognition_service/src/api/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/tools/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(ai): read tool overflowing context

[#314](https://github.com/macro-inc/macro/pull/314), merged 2025-11-24.

## Symptom

Reading a large channel transcript through the AI read tool could overflow the model context.

## Root cause

`Read` in `ai_tools/src/read.rs` called `get_channel_transcript` with no time cutoff or message limit.

## Fix

Cap channel transcripts at 300 messages and apply a seven-day cutoff by default. Expose `messages_since` for a different time window and retrieve single channel messages with zero surrounding messages. Update the tool schema and debug mock for the new input.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

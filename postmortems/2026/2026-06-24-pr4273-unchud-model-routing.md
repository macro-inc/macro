---
pr: 4273
title: "fix(ai): unchud model routing"
date: 2026-06-24
area: "ai"
crates: []
paths:
  - "docker-compose.yml"
  - "flake.lock"
  - "js/app/packages/core/component/AI/component/debug/HttpStream.tsx"
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
  - "js/app/packages/core/component/AI/constant/model.ts"
  - "js/app/packages/queries/chat.ts"
  - "js/app/packages/service-clients/service-cognition/client.ts"
  - "js/app/packages/service-clients/service-cognition/generated/client.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/chatResponse.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/chatResponseModel.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/httpSendChatMessageRequest.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/model.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/modelAccess.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/modelsResponse.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/sendChatMessagePayloadAllOf.ts"
  - "js/app/packages/service-clients/service-cognition/openapi.json"
  - "js/app/scripts/generate-api-schema.ts"
  - "js/app/scripts/generate-dcs-models.ts"
  - "js/app/scripts/generate-dcs-types.ts"
  - "rust/cloud-storage/agent/src/agent_loop.rs"
  - "rust/cloud-storage/agent/src/completion.rs"
  - "rust/cloud-storage/agent/src/convert.rs"
  - "rust/cloud-storage/agent/src/convert/test.rs"
  - "rust/cloud-storage/agent/src/error.rs"
  - "rust/cloud-storage/agent/src/lib.rs"
  - "rust/cloud-storage/agent/src/model/anthropic.rs"
  - "rust/cloud-storage/agent/src/model/mod.rs"
  - "rust/cloud-storage/agent/src/model/openai.rs"
  - "rust/cloud-storage/agent/src/model/predefined_model.rs"
  - "rust/cloud-storage/agent/src/model/router.rs"
  - "rust/cloud-storage/agent/src/model/router/anthropic.rs"
  - "rust/cloud-storage/agent/src/model/router/openai.rs"
  - "rust/cloud-storage/agent/src/model/router/test.rs"
  - "rust/cloud-storage/agent/src/model/test.rs"
  - "rust/cloud-storage/agent/src/model/types.rs"
  - "rust/cloud-storage/agent/src/provider_env.rs"
  - "rust/cloud-storage/ai_tools/src/subagent.rs"
  - "rust/cloud-storage/call/src/outbound/ai_call_summarizer.rs"
  - "rust/cloud-storage/chat/src/domain/models/chat.rs"
  - "rust/cloud-storage/chat/src/domain/models/mod.rs"
  - "rust/cloud-storage/chat/src/domain/models/model_access.rs"
  - "rust/cloud-storage/chat/src/domain/ports/model_access.rs"
  - "rust/cloud-storage/chat/src/domain/service/model_access.rs"
  - "rust/cloud-storage/chat/src/domain/service/model_access/test.rs"
  - "rust/cloud-storage/chat/src/inbound/http/extractors.rs"
  - "rust/cloud-storage/chat/src/inbound/http/mod.rs"
  - "rust/cloud-storage/chat/src/inbound/http/models.rs"
  - "rust/cloud-storage/document_cognition_service/Cargo.toml"
  - "rust/cloud-storage/document_cognition_service/src/api/chats/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message/test.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/swagger.rs"
  - "rust/cloud-storage/document_cognition_service/src/core/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/core/model.rs"
  - "rust/cloud-storage/document_cognition_service/src/model/chats.rs"
  - "rust/cloud-storage/document_cognition_service/src/model/stream.rs"
  - "rust/cloud-storage/document_cognition_service/src/models_bin.rs"
  - "rust/cloud-storage/document_cognition_service/src/service/chat_renamer.rs"
  - "rust/cloud-storage/document_cognition_service/src/service/get_chat.rs"
  - "rust/cloud-storage/memory/src/domain/service.rs"
  - "rust/cloud-storage/task_dedup/src/outbound/judge.rs"
severity: user-facing
source: enriched
---

# fix(ai): unchud model routing

[#4273](https://github.com/macro-inc/macro/pull/4273), merged 2026-06-24.

## Symptom

_not recorded_

## Root cause

The frontend model constants used bare provider API names, and chat fetched a separate
list of available models through the cognition client.

## Fix

`js/app/packages/core/component/AI/constant/model.ts` uses provider-prefixed identifiers
for routing. `ChatInput.tsx` uses the frontend model set, and
`js/app/packages/queries/chat.ts` and the cognition client remove the old models query.

## How it was found

_not recorded_

## Prevention

The diff changes model, conversion, access, and chat request tests in
`rust/cloud-storage/agent/src/model/test.rs`, `agent/src/convert/test.rs`,
`chat/src/domain/service/model_access/test.rs`, and
`document_cognition_service/src/api/stream/chat_message/test.rs`. It removes the old
router tests.

## Prior art

None found.

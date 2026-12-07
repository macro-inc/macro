---
pr: 3204
title: "fix(comms): persist mention edits on patch_message"
date: 2026-05-12
area: "comms"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/create-message-editor.ts"
  - "js/app/packages/channel/Input/message-payload.ts"
  - "js/app/packages/queries/channel/message.ts"
  - "js/app/packages/service-clients/service-comms/generated/models/index.ts"
  - "js/app/packages/service-clients/service-comms/generated/models/patchMessageRequest.ts"
  - "js/app/packages/service-clients/service-comms/generated/models/patchMessageRequestMentions.ts"
  - "js/app/packages/service-clients/service-comms/openapi.json"
  - "rust/cloud-storage/comms_service/src/api/channels/patch_message.rs"
severity: user-facing
source: enriched
---

# fix(comms): persist mention edits on patch_message

[#3204](https://github.com/macro-inc/macro/pull/3204), merged 2026-05-12.

## Symptom

Search and downstream mention consumers missed mentions added while editing a channel message.

## Root cause

The patch endpoint wrote `comms_messages.content` without updating `comms_entity_mentions`.

## Fix

Pass expanded snapshot mentions through `create-message-editor.ts` and the patch mutation. `patch_message.rs` replaces existing mention rows in a transaction and handles sharing for non-user mentions using the send flow's behavior.

## How it was found

A message with an edited-in mention was absent from mention-filtered search.

## Prevention

No new regression test added.

## Prior art

- [#2783](https://github.com/macro-inc/macro/pull/2783): Updated the same message edit path to persist attachments supplied by an edit.

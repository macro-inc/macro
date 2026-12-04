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
source: backfilled
---

# fix(comms): persist mention edits on patch_message

[#3204](https://github.com/macro-inc/macro/pull/3204), merged 2026-05-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Editing a channel message updates `comms_messages.content` but never touches `comms_entity_mentions`, so any `<m-user-mention>` added in the edit is invisible to the search indexer and downstream consumers (the original linked message had Sean's mention added on edit, which is why `@sean` filtering didn't include it). Patch now accepts `mentions`, replaces the message's mention rows in a transaction, and fans out share permissions for non-user entity mentions the same way `post_message` does. Frontend threads the snapshot's expanded mentions through `usePatchMessageMutation`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

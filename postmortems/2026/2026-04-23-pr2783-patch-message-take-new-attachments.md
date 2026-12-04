---
pr: 2783
title: "fix(channels): patch message take new attachments"
date: 2026-04-23
area: "channels"
crates: []
paths:
  - "js/app/package.json"
  - "js/app/packages/channel/Channel/create-message-editor.ts"
  - "js/app/packages/channel/Channel/message-editing.ts"
  - "js/app/packages/channel/Channel/tests/message-editing.test.ts"
  - "js/app/packages/channel/Input/index.ts"
  - "js/app/packages/channel/Input/message-payload.ts"
  - "js/app/packages/queries/channel/message.ts"
  - "js/app/packages/service-clients/service-comms/client.ts"
  - "js/app/packages/service-clients/service-comms/generated/models/index.ts"
  - "js/app/packages/service-clients/service-comms/generated/models/patchMessageRequest.ts"
  - "js/app/packages/service-clients/service-comms/generated/models/patchMessageRequestAttachmentsToAdd.ts"
  - "js/app/packages/service-clients/service-comms/openapi.json"
  - "js/bun.lock"
  - "rust/cloud-storage/comms_service/src/api/channels/patch_message.rs"
  - "rust/cloud-storage/comms_service/src/api/channels/post_message.rs"
severity: user-facing
source: enriched
---

# fix(channels): patch message take new attachments

[#2783](https://github.com/macro-inc/macro/pull/2783), merged 2026-04-23.

## Symptom

Editing a channel message could remove attachments but could not add them.

## Root cause

The message editor and `comms_service/src/api/channels/patch_message.rs` only carried deletion IDs for attachment edits.

## Fix

The editor derives new attachments and sends them as `attachments_to_add`, including when the text stays the same. The API adds them and publishes updated attachment state, and the query mutation updates the local list.

## How it was found

_not recorded_

## Prevention

`channel/Channel/tests/message-editing.test.ts` is updated alongside the new attachment diff.

## Prior art

None found.

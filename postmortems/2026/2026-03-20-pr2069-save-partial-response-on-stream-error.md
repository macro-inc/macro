---
pr: 2069
title: "fix(ai): save partial response on stream error."
date: 2026-03-20
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message.rs"
severity: user-facing
source: enriched
---

# fix(ai): save partial response on stream error.

[#2069](https://github.com/macro-inc/macro/pull/2069), merged 2026-03-20.

## Symptom

A chat stream error could leave the partial assistant response unsaved.

## Root cause

The error branch in `stream_and_save_message` returned from the task before the conversation-save code ran.

## Fix

Break out of the stream loop on error in `chat_message.rs`. Execution can then reach the existing conversation save with the messages collected so far.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1542](https://github.com/macro-inc/macro/pull/1542): Earlier change to stream termination behavior in the same message flow.

---
pr: 796
title: "fix(dcs): attachments breaking due to serialization issue"
date: 2026-01-06
area: "dcs"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/api/ws/chat_message/ai_request.rs"
  - "rust/cloud-storage/model/src/document/basic.rs"
  - "rust/cloud-storage/model/src/document/mod.rs"
  - "rust/cloud-storage/model/src/document/test.rs"
severity: user-facing
source: enriched
---

# fix(dcs): attachments breaking due to serialization issue

[#796](https://github.com/macro-inc/macro/pull/796), merged 2026-01-06.

## Symptom

Chat attachments with document metadata could fail to deserialize when the document had no deletion timestamp.

## Root cause

`DocumentBasic.deleted_at` omitted `None` in serialization despite using a custom timestamp deserializer that expected the field.

## Fix

`model/src/document/basic.rs` now emits the field even when it is null. AI request tracing also excludes the static system prompt and JWT.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/model/src/document/test.rs` adds `test_document_basic_serde_roundtrip`, `test_document_basic_serde_minimal`, and `test_document_basic_serde_with_deleted_at`.

## Prior art

None found.

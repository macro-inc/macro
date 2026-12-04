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
source: backfilled
---

# fix(dcs): attachments breaking due to serialization issue

[#796](https://github.com/macro-inc/macro/pull/796), merged 2026-01-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add tests for round trip serializing on `BasicDocument`
- Remove `skip_serializing_if=Option::is_none` from `BasicDocument`
- Improve logging

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 5090
title: "fix(chat): allow anonymous view of publicly-shared chats"
date: 2026-07-23
area: "chat"
crates:
  - "chat"
  - "document_cognition_service"
paths:
  - "crates/chat/src/domain/service/chat.rs"
  - "crates/chat/src/inbound/http/router.rs"
  - "crates/chat/src/inbound/test.rs"
  - "services/document_cognition_service/src/api/chats/mod.rs"
severity: user-facing
source: backfilled
---

# fix(chat): allow anonymous view of publicly-shared chats

[#5090](https://github.com/macro-inc/macro/pull/5090), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removes DCS's blanket auth gate from the read-only GET /{chat_id} route so anonymous public-link viewers can reach the ChatAccessLevelExtractor's own public-share check instead of being 401'd beforehand (macro-2580).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

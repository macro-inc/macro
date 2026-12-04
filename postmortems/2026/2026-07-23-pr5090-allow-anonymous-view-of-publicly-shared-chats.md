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
source: enriched
---

# fix(chat): allow anonymous view of publicly-shared chats

[#5090](https://github.com/macro-inc/macro/pull/5090), merged 2026-07-23.

## Symptom

Opening a publicly shared chat link while signed out returned HTTP 401.

## Root cause

The cognition service applied a blanket auth gate to the chat-ID routes before `ChatAccessLevelExtractor` could evaluate public-link permission. The chat service also assumed every view receipt had an authenticated user.

## Fix

`chat_view_router` isolates the read-only route so it reaches the public-share access check. `crates/chat/src/domain/service/chat.rs` derives the anonymous viewer's access level from its receipt.

## How it was found

_not recorded_

## Prevention

`crates/chat/src/inbound/test.rs` updates the route test harness to merge the read-only and authenticated route groups.

## Prior art

None found.

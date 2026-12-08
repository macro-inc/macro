---
pr: 9036
title: "fix(whatsapp): show owners as their Macro user and group subjects as text"
date: 2026-10-28
area: "whatsapp"
crates:
  - "external_chat"
  - "web"
  - "whatsapp_session_service"
paths:
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/components/system-line.tsx"
  - "apps/web/src/features/external-chat/core/message-data.test.ts"
  - "apps/web/src/features/external-chat/core/message-data.ts"
  - "crates/external_chat/src/domain/rich.rs"
  - "crates/external_chat/src/domain/rich/test.rs"
  - "crates/external_chat/src/domain/timeline/view.rs"
  - "crates/external_chat/src/domain/timeline/view/test.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp/events/rich.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp/events/rich/test.rs"
severity: user-facing
source: enriched
---

# fix(whatsapp): show owners as their Macro user and group subjects as text

[#9036](https://github.com/macro-inc/macro/pull/9036), merged 2026-10-28.

## Symptom

Imported group messages displayed a generic participant name for the connected account owner. Group creation notices could show raw JSON instead of a group name.

## Root cause

The web preferred provider display names even for linked users. The import treated the first group creation parameter as a subject even when it contained serialized metadata.

## Fix

Resolve linked authors and system-line participants through their app identity. Use `created_subject` in the provider mapping and timeline projection to extract a subject from either input form.

## How it was found

_not recorded_

## Prevention

Add tests in `external-chat/core/message-data.test.ts`, `external_chat/src/domain/rich/test.rs`, `timeline/view/test.rs`, and the session service event tests.

## Prior art

None found.

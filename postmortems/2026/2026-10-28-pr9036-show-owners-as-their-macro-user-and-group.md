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
source: backfilled
---

# fix(whatsapp): show owners as their Macro user and group subjects as text

[#9036](https://github.com/macro-inc/macro/pull/9036), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Two rendering bugs in an added WhatsApp group whose history was imported:

- Every message and system line the account owner sent from their phone
  was labelled "WhatsApp participant", next to the owner's own Macro
  avatar. Ingest attributed them correctly (the person row is bound to
  the owner's Macro user), but phones send no push name with the owner's
  own messages, so the person has no display name. DSS falls back to
  "WhatsApp participant", and the web showed that provider name in
  preference to the Macro identity.
- The "created the group" line read
  `created the group “{"reason":0,"parent_group_jid":null,…}”`. Newer
  phones send a group-create stub's first parameter as a JSON object of
  creation metadata (with a `subject` that may be null), not the subject,
  and the stub mapping stored it as the line's value.

## Fix

- `external_chat::domain::rich::created_subject` reads the subject from
  either form: a plain subject, or the metadata object's `subject`.
- The session service applies it when mapping a `GroupCreate` stub, and
  the timeline view applies it again to stored lines (as it already does
  for sender links), so rows imported before this read correctly
  without a re-import.
- Web: senders with a Macro user render like Chat's, with their Macro
  name and avatar; `imported_author` is only set for people outside
  Macro. System lines resolve actors and participants that have a Macro
  user the same way. Other members keep their WhatsApp push names.

Both fixes apply on read, so existing imported rows display correctly
once deployed; nothing needs a backfill or re-import.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/external-chat/core/message-data.test.ts`

## Prior art

_not recorded_

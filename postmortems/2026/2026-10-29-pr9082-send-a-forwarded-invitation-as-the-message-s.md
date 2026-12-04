---
pr: 9082
title: "fix(calendar): send a forwarded invitation as the message's calendar body"
date: 2026-10-29
area: "calendar"
crates:
  - "email"
paths:
  - ".sqlx/query-4ce2488ef69065e6459d7584600761b2bf64cef0f62c7449fecf35a6ab3ecac8.json"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/email/src/outbound/email_pg_repo/test/message.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): send a forwarded invitation as the message's calendar body

[#9082](https://github.com/macro-inc/macro/pull/9082), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Staging a file on a draft (`insert_draft_attachment`) dropped its `is_inline` and `content_id`, so an outside organizer's forwarded invitation went out with its `text/calendar; method=REQUEST` part as a plain `invite.ics` attachment instead of the message's calendar body that delivery builds for an inline calendar part; the insert now stores both, which delivery already reads back. The only caller is `StagedAttachmentSender::stage`, which always passes no Content-ID and copies `is_inline` from the caller: the event forward sets it only on the invitation's calendar part, the SendEmail tool's Macro documents are never inline, composer inline images are staged through the upload-reservation and draft-transfer inserts, which already stored both fields, and signatures are HTML in the body that stage nothing, so nothing else changes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

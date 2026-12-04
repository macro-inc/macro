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
source: enriched
---

# fix(calendar): send a forwarded invitation as the message's calendar body

[#9082](https://github.com/macro-inc/macro/pull/9082), merged 2026-10-29.

## Symptom

Forwarding an outside organizer's invitation sent the calendar part as a file attachment instead of the message's calendar body.

## Root cause

`insert_draft_attachment` did not persist the staged attachment's `is_inline` or `content_id`.

## Fix

Insert both fields in `email_pg_repo/message.rs`. Delivery can then recognize the staged invitation as an inline calendar part.

## How it was found

_not recorded_

## Prevention

Added inline staging coverage in `email_pg_repo/test/message.rs`.

## Prior art

None found.

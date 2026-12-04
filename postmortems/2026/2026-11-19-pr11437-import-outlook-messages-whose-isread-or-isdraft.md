---
pr: 11437
title: "fix(email): import Outlook messages whose isRead or isDraft is null"
date: 2026-11-19
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/src/outbound/outlook/messages.rs"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_api_client/src/outbound/outlook/wire.rs"
severity: user-facing
source: backfilled
---

# fix(email): import Outlook messages whose isRead or isDraft is null

[#11437](https://github.com/macro-inc/macro/pull/11437), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Graph returns `"isRead": null` for some Outlook messages. The message decoder took `isRead` as a plain boolean, so the read failed with "invalid Microsoft Graph response: unexpected value at isRead". The message was refused as a permanent failure three times, abandoned, and never stored. A missing `isRead` already decoded as unread; only an explicit null was rejected.

A public report of this Graph shape has `isDraft`, `createdDateTime`, `lastModifiedDateTime` and `receivedDateTime` null too. The decoder stops at its first bad field, and Graph sends `isDraft` right after `isRead`, so the error alone cannot rule out a null `isDraft` as well.

## Fix

`wire::Message.is_read` and `is_draft` become `Option<bool>`, and `normalize` reads `None` (null or missing) as unread and not a draft. The dates were already optional. Every Outlook read that decodes a Graph message shares that decoder: the message read, the organization read and the recent-inbox read.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 10481
title: "fix(email): import every message in Outlook folders, not the newest 100"
date: 2026-11-12
area: "email"
crates:
  - "email"
  - "email_api_client"
paths:
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/sync.rs"
  - "crates/email_api_client/src/outbound/outlook/sync/test.rs"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
severity: user-facing
source: backfilled
---

# fix(email): import every message in Outlook folders, not the newest 100

[#10481](https://github.com/macro-inc/macro/pull/10481), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

An Outlook mailbox's initial import reported complete while every folder with more than 100 messages held only its newest 100. Graph reads `$top` on `me/mailFolders/{id}/messages/delta` as a cap on the whole delta round, not a page size: with `$top=100` it pages 10 ids at a time, stops after 100 and returns the deltaLink. The stream commits that deltaLink as its checkpoint and marks the folder `initial_complete`, and later rounds from it return only new changes, so the 2-minute polls never recover the older mail. Inbox-backed views reach back only a few days and All mail has gaps.

Measured directly against Graph on a test mailbox, one folder seeded with 250 messages, counting ids until the deltaLink:

| Request | Pages | Ids | Rounds after the deltaLink |
| --- | --- | --- | --- |
| `$top=100` (before) | 11 | 100 | empty |
| No `$top`, `Prefer: odata.maxpagesize=100` (after) | 3 | 250 | empty |
| No `$top`, no page size | 26 | 250 | empty |

## Fix

The folder delta request drops `$top` and asks for 100-item pages with `Prefer: odata.maxpagesize=100`. Graph does not carry that preference in the nextLink, so every page of the round sends it, through a new `get_delta_page` read in `transport.rs`. It is sent as its own `Prefer` line after the existing `IdType="ImmutableId"` line, which stays byte for byte as before; if Graph ever ignored the second line the round would still be complete, at Graph's default 10 per page.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

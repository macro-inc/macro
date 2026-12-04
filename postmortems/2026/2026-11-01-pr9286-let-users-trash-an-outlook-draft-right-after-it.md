---
pr: 9286
title: "fix(email): let users trash an Outlook draft right after it autosaves"
date: 2026-11-01
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-70074b9300d224c8f60445a89834b39f5d641e76099a633999bc0583d4c68474.json"
  - ".sqlx/query-8f79723e03feac3b2c758fcd2ca090c2570443650ed036c84d2213b38416ab45.json"
  - ".sqlx/query-bc3d7668db5f473f6a35cb237c9162548a4f80ec6414d9e1f42a8b7374603ef6.json"
  - ".sqlx/query-c5e81a2428957d4ae7ecbb8321c92d62aaef2751bdda44847d78b7cd8104d3ed.json"
  - ".sqlx/query-ecf3a30d7bfcfbda69fcf33c68fb8a009d907ae570d8b388b2880fbd564913f1.json"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): let users trash an Outlook draft right after it autosaves

[#9286](https://github.com/macro-inc/macro/pull/9286), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

Trashing an Outlook draft a few seconds after it autosaved failed. The composer showed "Failed to delete draft", and the draft stayed "Not synced" with "Discard could not be confirmed" until the user clicked Retry discard.

After each autosave, the Outlook draft worker leases the draft for every step that writes the save to Outlook (create, patch, attachments, ready). `delete_draft_message` refused a discard whenever that lease was active, and the service reported it as `MessageDeliveryConflict`, which reaches the client as GraphQL code `INVALID`.

## Fix

```
autosave -> worker claims the draft (lease) -> POST/PATCH to Outlook -> step ends -> next claim
                         ^                                                              |
  discard, before: refused with INVALID                                                 |
  discard, now:    delete_requested is recorded, the worker keeps its lease  ---------->  Outlook draft deleted
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

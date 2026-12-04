---
pr: 10685
title: "fix(email): import Outlook mail whose sender or recipient has no address"
date: 2026-11-13
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/src/outbound/outlook/contacts.rs"
  - "crates/email_api_client/src/outbound/outlook/contacts/test.rs"
  - "crates/email_api_client/src/outbound/outlook/messages.rs"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_api_client/src/outbound/outlook/wire.rs"
severity: user-facing
source: backfilled
---

# fix(email): import Outlook mail whose sender or recipient has no address

[#10685](https://github.com/macro-inc/macro/pull/10685), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Microsoft Graph sometimes returns a sender or recipient as an `emailAddress` that has a name but no `address`. The Outlook decoder required `address`, so the whole message failed to decode with a permanent error. Since #10107 such a message is abandoned after three tries, so it is never imported. In recent abandonment logs this was by far the most common reason an Outlook message was abandoned. It shows up in `from`, in `toRecipients` (nearly always the first recipient) and in `ccRecipients`. Contact email addresses use the same wire type, so a contact with such an entry fails its whole contacts delta page.

## Fix

`wire::Address.address` is now optional, and so is a recipient's `emailAddress`. When the address is missing, null or blank, `contact()` returns `None`: the message's `from` becomes `None`, and the recipient lists leave that entry out. Gmail's decoder already does the same with an address header that holds no address, because `parse_address_header` only yields addresses. So everything downstream already handles both shapes:

- **Storage:** a message with no sender is stored with no `from_contact_id`.
- **Notifications and events:** they treat the sender as optional.
- **CRM:** it is fed only the addresses it receives.
- **Recipient lists:** contacts, participants, search and reply recipients read these lists, and a shorter list needs no change. The Outlook ingest tests already import messages with no sender and no recipients.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

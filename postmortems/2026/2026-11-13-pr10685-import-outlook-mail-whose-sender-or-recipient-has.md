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
source: enriched
---

# fix(email): import Outlook mail whose sender or recipient has no address

[#10685](https://github.com/macro-inc/macro/pull/10685), merged 2026-11-13.

## Symptom

Some Outlook messages were never imported, and contacts with the same missing address shape could fail an entire delta page.

## Root cause

The shared Outlook wire address type required an address even when the provider supplied only a name.

## Fix

Make the wire address and recipient address object optional. Skip missing or blank addresses in message contact conversion and filter missing values in `crates/email_api_client/src/outbound/outlook/contacts.rs`.

## How it was found

Abandonment logs showed missing addresses as the most common Outlook message decode failure.

## Prevention

Cover address handling in `crates/email_api_client/src/outbound/outlook/test.rs` and `contacts/test.rs`.

## Prior art

- [#10107](https://github.com/macro-inc/macro/pull/10107): stopped retrying permanent per-message errors.

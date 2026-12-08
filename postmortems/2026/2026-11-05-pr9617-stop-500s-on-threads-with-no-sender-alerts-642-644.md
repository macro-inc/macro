---
pr: 9617
title: "fix(email-search): stop 500s on threads with no sender (alerts 642/644)"
date: 2026-11-05
area: "email-search"
crates:
  - "email_db_client"
paths:
  - ".sqlx/query-65534e2c228491519d074a22ad62454a831e54f54cd77a582dc1f8d386103706.json"
  - ".sqlx/query-d47de9234302e9f1e022748731c4bc4400c9aa390e0e020f8674c63861917e7e.json"
  - ".sqlx/query-ef419a492910d146d323a17fb15745fc39a407f5f96c27fe929aee41e39cb9d5.json"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/messages/get.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_db_client/src/user_history.rs"
  - "crates/email_db_client/src/user_history/test.rs"
severity: user-facing
source: enriched
---

# fix(email-search): stop 500s on threads with no sender (alerts 642/644)

[#9617](https://github.com/macro-inc/macro/pull/9617), merged 2026-11-05.

## Symptom

Some `POST /dss/search` requests returned HTTP 500 when a thread's latest message had no sender contact.

## Root cause

The latest-message lateral query left joins email contacts but forced the nullable sender into a non-null SQLx field.

## Fix

The summary query decodes sender fields as optional and supplies empty display values when the contact is absent. The sender lookup in `messages/get.rs` also handles absent sender data.

## How it was found

Production 5xx alerts and a column decoding error pointed to `latest_msg.sender`.

## Prevention

`email_db_client/src/user_history/test.rs` and `messages/test.rs` cover missing contacts.

## Prior art

- [#9283](https://github.com/macro-inc/macro/pull/9283): Updated the same email search summary query's message selection.

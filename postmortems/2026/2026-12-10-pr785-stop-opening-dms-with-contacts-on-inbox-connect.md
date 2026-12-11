---
pr: 785
title: "fix(email): stop opening DMs with contacts on inbox connect"
date: 2026-12-10
area: "email"
crates:
  - "email_core"
  - "email_db_client"
  - "email_service"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-08e7175628f5252818f5e30174baa41a272cb34d12c9f50d9a7c3cc7913dfa4b.json"
  - ".sqlx/query-6fe843846a518b0b1892c91eba4ebc55371e92d5b43b60bfe737c16b2387ef5a.json"
  - "Cargo.lock"
  - "crates/email/email/core/src/backfill_jobs/worker/completion.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/initialization.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/lifecycle_ports.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/test/lifecycle.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/test/lifecycle_fakes.rs"
  - "crates/email/email_db_client/fixtures/address_book_and_top_contacts.sql"
  - "crates/email/email_db_client/src/contacts/get.rs"
  - "crates/email/email_db_client/src/contacts/get/test.rs"
  - "postmortems/2026/2026-12-10-pr785-stop-opening-dms-with-contacts-on-inbox-connect.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/outbound/backfill_jobs/worker/effects.rs"
  - "services/email_service/src/util/contact_dms.rs"
  - "services/email_service/src/util/contact_dms/test.rs"
  - "services/email_service/src/util/mod.rs"
severity: user-facing
source: written
---

# fix(email): stop opening DMs with contacts on inbox connect

[#785](https://github.com/macro-inc/macro-internal/pull/785).

## Symptom

After connecting a primary inbox, a user's channel list filled with empty DMs: one with every same-domain address in their synced address book (up to 200) and one with each of their ten most-emailed addresses. The other person, when they had an account, saw the empty DM too.

## Root cause

The email backfill called `ensure_dms` for contacts on purpose: after contact sync for same-domain colleagues, and after the backfill for top sent-to contacts ([macro#7739](https://github.com/macro-inc/macro/pull/7739)). Address-book and sent-mail contacts are not teammates, and most of them had never been messaged in Macro.

## Fix

Removed both backfill effects, their implementation in `email_service`, and the two queries only they used. A contact's DM is now created by `get_or_create_dm` when the first message is sent. Teammate DMs still come from the `teammate-dms` consumer on team join.

## How it was found

A user request to keep the DM list to conversations that exist.

## Prevention

The backfill lifecycle has no DM effect left to call, and the lifecycle tests pin its effect order. Nothing outside channels, team join and send paths calls `ensure_dms`.

## Prior art

- [macro#9341](https://github.com/macro-inc/macro/pull/9341) `postmortems/2026/2026-11-05-pr9341-create-dms-on-the-first-message-not-when-opening.md`: the web app stopped creating a DM when a person is opened and creates it on the first message; this removes the backend path that still created them.

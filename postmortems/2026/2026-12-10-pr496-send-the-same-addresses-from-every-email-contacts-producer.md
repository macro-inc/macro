---
pr: 496
title: "fix(contacts): send the same addresses from every email contacts producer"
date: 2026-12-10
area: "contacts"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-04561284a422514a5c050c734379917ff53eb1533058049f495c79440e90a330.json"
  - ".sqlx/query-09a4304d1403cd43a4c3d18a47fa7b0a8229b8bee6ce0e10769408f51dc0aeef.json"
  - ".sqlx/query-5a7f1cedb351ef8b5ab6f80efdd3bdc4ea53b05f1fa91326c6a0cdede466e6b3.json"
  - ".sqlx/query-bcbaaa06fffa75a82e66030d42e2aaa89d56232566edc15d9e9b819b9b02aea9.json"
  - ".sqlx/query-dabc8b43a3822055f5785982b39cec6c56a5e35282d065ed17eb6c8655006b84.json"
  - "crates/email/email/core/src/backfill_jobs/worker/seed.rs"
  - "crates/email/email/core/src/backfill_jobs/worker/test/seed_attachment.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/imports.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message/contacts.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message/test.rs"
  - "crates/email/email/core/src/mailbox/projection.rs"
  - "crates/email/email/core/src/mailbox/projection/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/contacts.rs"
  - "crates/email/email/outbound/src/mailbox_pg/contacts/test.rs"
  - "crates/email/email_db_client/src/contacts/get.rs"
  - "crates/email/email_db_client/src/contacts/get/test.rs"
  - "postmortems/2026/2026-12-10-pr496-send-the-same-addresses-from-every-email-contacts-producer.md"
  - "services/email_service/src/bin/backfill_contacts/README.md"
  - "services/email_service/src/outbound/scheduled_delivery.rs"
  - "services/email_service/src/outbound/scheduled_delivery/test.rs"
  - "services/email_service/src/util/sync_contacts.rs"
  - "services/email_service/src/util/sync_contacts/test.rs"
severity: user-facing
source: written
---

# fix(contacts): send the same addresses from every email contacts producer

[#496](https://github.com/macro-inc/macro-internal/pull/496).

## Symptom

Contacts built from email disagreed by path: Outlook address-book entries never became contacts, senders of spam, junk and trash mail did, and one address could appear under two ids depending on which path recorded it.

## Root cause

Each email contacts producer filtered addresses on its own. The Outlook address-book projection had no contacts step at all. Gmail live sync computed the spam/trash flag but never passed it to `handle_contacts_sync`, and neither the end-of-backfill query nor the Outlook projection checked spam, junk or trash. `dedupe_emails` stripped plus tags on Gmail live recipients and the end-of-backfill query (#547 has since kept them there and on scheduled sends), and some producers, scheduled sends among them, dropped the inbox's own address while others kept it.

## Fix

Every producer now sends addresses trimmed and lowercased with plus tags kept, includes the owner's own addresses, and skips mail in spam, junk or trash when it sees it; the legacy edge and the inbox list receive the same list. Committed Outlook address-book pages queue an `AddressBookContacts` projection event in the same transaction. The end-of-backfill query reads each provider's own spam/trash marker so Gmail stays an index-only read.

## How it was found

Code reading while comparing `email_contacts` with `contact_inbox_members` during the list-aware contacts rollout.

## Prevention

Tests for each producer: Gmail live sync (`inbox_sync/test/imports.rs`), the sent-message seed (`seed_attachment.rs`), the end-of-backfill query (`email_db_client` `contacts/get/test.rs`), the Gmail address book (`sync_contacts/test.rs`), the Outlook projection and address-book event (`mailbox/projection/test.rs`), scheduled sends (`upsert_message/test.rs`, `scheduled_delivery/test.rs`), and the address-book outbox write (`mailbox_pg/contacts/test.rs`).

## Prior art

- [#283](https://github.com/macro-inc/macro/pull/283) postmortems/2025/2025-11-21-pr283-contacts-upload-exclude-emails-with-a-plus-in-them.md: added `dedupe_emails` to strip plus tags on two producers; #547 and this PR deliberately reverse it and keep tagged addresses as written on every producer.
- [#547](https://github.com/macro-inc/macro-internal/pull/547) postmortems/2026/2026-12-10-pr547-record-sent-subaddress-recipients-in-contacts.md: stopped `dedupe_emails` stripping plus tags and added the scheduled-send producer; this PR makes that producer keep the owner's own address like the rest.
- [#1285](https://github.com/macro-inc/macro/pull/1285) postmortems/2026/2026-02-03-pr1285-don-t-populate-spam-trash-email-messages.md: gated spam and trash out of search indexing by label; contacts producers lacked the same gate.
- [#7058](https://github.com/macro-inc/macro/pull/7058) postmortems/2026/2026-09-26-pr7058-stop-pinning-one-person-s-name-onto-every-email.md: the Gmail address-book sync bypassed shared normalisation; the same per-producer drift caused this bug.

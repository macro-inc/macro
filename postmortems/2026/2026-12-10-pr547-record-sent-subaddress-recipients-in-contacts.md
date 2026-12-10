---
pr: 547
title: "fix(email): record sent subaddress recipients in contacts"
date: 2026-12-10
area: "email"
crates:
  - "email_core"
  - "email_db_client"
  - "email_e2e"
  - "email_service"
  - "email_utils"
paths:
  - "crates/email/email/core/src/mailbox/inbox_sync.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/imports.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message/contacts.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message/test.rs"
  - "crates/email/email_db_client/src/contacts/get/test.rs"
  - "crates/email/email_utils/src/generic_email.rs"
  - "crates/email/email_utils/src/generic_email/test.rs"
  - "crates/testing/email_e2e/tests/state_contacts.rs"
  - "postmortems/2026/2026-12-10-pr547-record-sent-subaddress-recipients-in-contacts.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/outbound/scheduled_delivery.rs"
  - "services/email_service/src/outbound/scheduled_delivery/test.rs"
  - "services/email_service/src/pubsub/scheduled/worker.rs"
severity: user-facing
source: written
---

# fix(email): record sent subaddress recipients in contacts

[#547](https://github.com/macro-inc/macro-internal/pull/547).

## Symptom

A newly emailed recipient (especially a `+`-subaddressed mailbox such as `user+tag@example.com`, or any Gmail recipient before an inbox watch push) did not appear in recipient suggestions even after `user.emailRecipientScores` returned a frecency score for the address and the app reloaded.

## Root cause

Two gaps prevented sent Gmail recipients from reaching the contacts directory (`contact_inbox_members` and `contacts_connections`):

1. `ScheduledDeliveryAdapter::complete` (`services/email_service/src/outbound/scheduled_delivery.rs`) recorded no contacts when a Gmail send committed, unlike Outlook and IMAP (`projection::correspondence` triggered on `confirm_sent`). Gmail sends relied entirely on a later watch push (`inbox_sync` `upsert_message`), and Google's REST `users.messages.send` API does not add recipients to Google People "Other contacts".
2. Both `inbox_sync` `upsert_message` and `email_db_client::contacts::get::fetch_contacts_emails_by_link_id` passed sent recipients through `email_utils::dedupe_emails`, which stripped `+...` before `@`. Subaddressed recipients were rewritten to their un-tagged base address instead of entering the contacts directory as distinct identities.

## Fix

Updated `email_utils::dedupe_emails` to trim, ASCII-lowercase, drop empty strings, and deduplicate exact addresses in first-seen order while preserving `+` subaddress tags across live Gmail sync and backfill callers. Added `sent_recipient_contacts` in `email_core` and wired `contacts_ingress` into `ScheduledDeliveryAdapter::complete` so committed Gmail deliveries immediately enqueue `ContactConnection` edges and `record_inbox_contacts` entries on best effort, matching Outlook and IMAP `confirm_sent`.

## How it was found

Verification of sent-mail recipient frecency ranking showed `user.emailRecipientScores` returning a newly emailed subaddressed recipient that remained absent from `contact_inbox_members`, `contact_list_members`, and composer suggestions after reload.

## Prevention

Updated `email_utils::generic_email::test` and added regression tests in `email_core` (`sent_message_contacts_preserve_plus_subaddresses` and `sent_recipient_contacts_preserves_plus_subaddresses_and_skips_self_and_generic`), `email_db_client` (`fetch_contacts_emails_by_link_id_preserves_plus_subaddresses`), `email_service` (`record_sent_contacts_publishes_plus_subaddresses_and_skips_self_and_generic`), and `email_e2e` (`sent_mail_connects_the_sender_with_each_recipient`).

## Prior art

- [macro-inc/macro#283](https://github.com/macro-inc/macro/pull/283) `postmortems/2025/2025-11-21-pr283-contacts-upload-exclude-emails-with-a-plus-in-them.md`: introduced `email_utils::dedupe_emails` stripping `+...` before `@` in `upsert_message.rs` and `fetch_contacts_emails_by_link_id`, rewriting subaddressed recipients into their base address.
- [macro-inc/macro#11710](https://github.com/macro-inc/macro/pull/11710): wired email contact producers to dual-write `enqueue_contact_connections` and `record_inbox_contacts` while omitting Gmail send completion (`scheduled_delivery.rs`).
- [macro-inc/macro#1216](https://github.com/macro-inc/macro/pull/1216) `postmortems/2026/2026-01-28-pr1216-contact-syncing-for-both-recipients-and-sender.md`: triggered email contact syncing only from `inbox_sync` `upsert_message.rs`, leaving Gmail sends dependent on watch pushes.
- [#250](https://github.com/macro-inc/macro-internal/pull/250) `postmortems/2026/2026-12-08-pr250-rank-composer-recipients-by-frecency-and-local-part.md`: added `user.emailRecipientScores`, which boosts recipients already present in the contacts directory without creating missing directory members.
- [macro-inc/macro#4950](https://github.com/macro-inc/macro/pull/4950) `postmortems/2026/2026-07-16-pr4950-preserve-explicit-email-contact-relationships.md`: established directed owner-to-recipient `ContactConnection` edges with self-edges excluded.
- [macro-inc/macro#8423](https://github.com/macro-inc/macro/pull/8423) `postmortems/2026/2026-10-22-pr8423-sync-the-other-contacts-when-an-address-is-not-a.md`: skip unparseable header addresses individually without logging raw address text or failing the batch.
- [macro-inc/macro#11163](https://github.com/macro-inc/macro/pull/11163) `postmortems/2026/2026-11-18-pr11163-keep-user-email-addresses-out-of-spans-and-logs.md`: skip `MacroUserIdStr` and email addresses in spans and logs.

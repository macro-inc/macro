---
pr: 1320
title: "fix(email): don't make the sender of queued mail their own contact"
date: 2026-12-12
area: "email"
crates:
  - "email_core"
  - "email_outbound"
  - "email_service"
paths:
  - ".sqlx/query-2eec730e4b7db33eec285ecd304e1d4cd99c2e3b31021d223ed728a9a5d6629e.json"
  - "crates/email/email/core/src/mailbox/projection.rs"
  - "crates/email/email/core/src/mailbox/projection/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/projection.rs"
  - "services/email_service/src/outbound/mailbox_projection/test.rs"
  - "postmortems/2026/2026-12-12-pr1320-don-t-make-the-sender-of-queued-mail-their-own-contact.md"
severity: user-facing
source: written
---

# fix(email): don't make the sender of queued mail their own contact

[#1320](https://github.com/macro-inc/macro-internal/pull/1320).

## Symptom

Sending mail from an Outlook inbox made the owner a contact of their own.
`outlook_sent_mail_connects_the_sender_with_each_recipient` failed in every
`Email end-to-end` run on main from #496 on.

## Root cause

Queuing a send clears `is_draft` on Macro's message row, and `is_sent` is set
only when Outlook confirms the send. In between, Outlook still holds the message
as a draft. `correspondence` read a message that was neither a draft nor sent
as received mail and connected the owner with its `from`, the owner. Until #496
the owner's address was always skipped, which hid this.

## Fix

The projection reads the provider's draft state (`mailbox_state.is_draft`).
A message the provider still holds as a draft and Macro hasn't marked sent
projects no correspondence, like a draft, whichever of the owner's addresses
it is from. Received mail, notes to self included, is unchanged.

## How it was found

The failing end-to-end scenario. Printing the contacts queue showed a message
holding only the owner's pair. Logging the projection showed the message in the
Drafts folder with the provider's draft flag set while Macro's row was not a
draft.

## Prevention

`queued_mail_from_the_owners_address_connects_nobody`,
`queued_mail_from_an_alias_of_the_owner_connects_nobody` and
`a_received_note_to_self_connects_the_owner_as_before` in
`mailbox/projection/test.rs`, next to the end-to-end scenario.

## Prior art

- #496 `postmortems/2026/2026-12-10-pr496-send-the-same-addresses-from-every-email-contacts-producer.md`:
  keeps the owner's own address as a contact on purpose.
- #547 `postmortems/2026/2026-12-10-pr547-record-sent-subaddress-recipients-in-contacts.md`:
  records a sent mail's recipients as contacts.
- macro-inc/macro#4950: owner-to-recipient pairs only.

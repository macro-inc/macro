---
pr: 905
title: "fix(email): drop Outlook mail deleted for good instead of showing it as archived"
date: 2026-12-11
area: "email"
crates:
  - "email_api_client_core"
  - "email_api_client_outbound"
  - "email_core"
  - "email_outbound"
  - "email_service"
  - "outlook_emulator"
paths:
  - ".sqlx/query-573b48c7b44beb4a63f8cc5d81b043614fcca9074a30285a78f773da87af4a73.json"
  - ".sqlx/query-5de687a53ae64fafc26097d9cca70b8391cf33d97a19615ff0413ea330e60d4f.json"
  - ".sqlx/query-e68a835ce62c397a42107c7914a9b642f41ea635db730e7e43bc7c016c153167.json"
  - "crates/email/email/core/src/mailbox.rs"
  - "crates/email/email/core/src/mailbox/recoverable_items.rs"
  - "crates/email/email/core/src/mailbox/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg.rs"
  - "crates/email/email/outbound/src/mailbox_pg/catalog.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/claim_order.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/imap.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/imap_startup.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/live_pass.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/notified_reads.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/outlook_import.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/outside_catalog.rs"
  - "crates/email/email_api_client/core/src/ports/mailbox.rs"
  - "crates/email/email_api_client/core/src/service/mailbox.rs"
  - "crates/email/email_api_client/outbound/src/outlook/messages.rs"
  - "crates/macro_db/macro_db_client/migrations/20261211104807_outlook_recoverable_folder_ids.sql"
  - "crates/testing/outlook_emulator/AGENTS.md"
  - "crates/testing/outlook_emulator/src/fault.rs"
  - "crates/testing/outlook_emulator/src/graph.rs"
  - "crates/testing/outlook_emulator/src/graph/messages.rs"
  - "crates/testing/outlook_emulator/src/lib.rs"
  - "crates/testing/outlook_emulator/src/mailbox.rs"
  - "crates/testing/outlook_emulator/src/test/faults.rs"
  - "crates/testing/outlook_emulator/src/test/sync.rs"
  - "docs/runbooks/outlook-sync.md"
  - "feature-flags.json"
  - "postmortems/2026/2026-12-11-pr905-drop-outlook-mail-deleted-for-good-instead-of-showing-it-as-archived.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/outbound/email_api/microsoft.rs"
  - "services/email_service/src/outlook_flags.rs"
severity: user-facing
source: written
---

# fix(email): drop Outlook mail deleted for good instead of showing it as archived

[#905](https://github.com/macro-inc/macro-internal/pull/905).

## Symptom

An Outlook email deleted for good (emptied out of Deleted Items, or deleted
with Shift+Delete) left Macro's Trash and showed up again in Archived and All
mail, instead of leaving Macro.

## Root cause

Exchange doesn't delete such mail at once: it moves it to a folder under
Recoverable Items (Deletions), which no folder listing shows, and Graph still
reads it by id until its retention ends. Deleted Items' delta round lists the
message as removed, and Macro re-reads it by id to settle it. The read found
it in a folder outside Macro's folder catalog, with no Inbox, Deleted Items or
Junk role, so it was stored as neither in the inbox nor in trash: archived.
Deleted Items' and Junk's own retention empties into the same folder, so most
mail stored this way was never deleted by hand.

## Fix

Discovery also reads the folders under `recoverableitemsroot` and keeps their
ids on the catalog's stream row. A message read in one of them is settled as
gone, as a 404 would settle it (the reversible `provider_missing` marker), and
is never stored; recovered in Outlook, it reads in its folder again and comes
back. Mail in any other folder the catalog lacks (one made since the last
discovery, or one hidden by design) is read as before. A failed Recoverable
Items read keeps the ids the last one found and doesn't fail discovery. The
new Graph read and the settling follow a backend flag.

## How it was found

A user-visible report, reproduced on the dev Outlook test inbox: the stored
copy of the deleted message named a folder the catalog didn't list, which
Graph names as Recoverable Items › Deletions.

## Prevention

The Outlook emulator now has Recoverable Items (Deletions, Versions, Purges),
outside every folder listing and `/me/messages`, readable by id and listed
under `recoverableitemsroot`, as Exchange does. `mailbox_pg` tests empty a
message out of Deleted Items and delete one for good under a notification
(both failed before the fix), recover one, fail the Recoverable Items read,
turn the flag off, and move a message into a folder made since discovery.

## Prior art

- [macro-inc/macro#11321](https://github.com/macro-inc/macro/pull/11321): the
  reversible `provider_missing` marker every read path filters; mail deleted
  for good settles through it rather than a new state.
- [macro-inc/macro#11455](https://github.com/macro-inc/macro/pull/11455):
  rechecks a deleted folder's mail once; a folder leaving the catalog was
  handled, mail read in a folder never in it was not.

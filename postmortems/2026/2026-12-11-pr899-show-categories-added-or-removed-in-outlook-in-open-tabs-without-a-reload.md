---
pr: 899
title: "fix(email): show categories added or removed in Outlook in open tabs without a reload"
date: 2026-12-11
area: "email"
crates:
  - "email_core"
  - "email_outbound"
  - "email_service"
  - "email_e2e"
paths:
  - ".sqlx/query-7f97a076beb6f3611f8f2a1ee71effc9335825a8b4095c7e598f0ac5af92b1b6.json"
  - ".sqlx/query-885d2af2ccfd9512ecd15f5fcf47957741f195023d9ea47ace9690b2c741f5c6.json"
  - "crates/email/email/core/src/mailbox/projection.rs"
  - "crates/email/email/core/src/mailbox/projection/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/ingest.rs"
  - "crates/email/email/outbound/src/mailbox_pg/progress/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/settings.rs"
  - "crates/email/email/outbound/src/mailbox_pg/settings/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/label_gains.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/organization_rereads.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/projection_retries.rs"
  - "crates/testing/email_e2e/coverage/entrypoints.tsv"
  - "crates/testing/email_e2e/coverage/sources.toml"
  - "crates/testing/email_e2e/tests/state_labels.rs"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-11-pr899-show-categories-added-or-removed-in-outlook-in-open-tabs-without-a-reload.md"
  - "services/email_service/src/mailbox_sync_worker/test.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
severity: user-facing
source: written
---

# fix(email): show categories added or removed in Outlook in open tabs without a reload

[#899](https://github.com/macro-inc/macro-internal/pull/899), opened 2026-12-11.

## Symptom

A category added or removed in Outlook showed in an open Macro tab only after a reload. This affected the sidebar's label list, the Labels dialog and `label:` suggestions in Mail search. The database had the change within five minutes, or as soon as a message carrying a new category was read.

## Root cause

Outlook categories reach the stored catalog two ways, and neither told the open tabs. The Gmail fix before this one gave the web a `refresh_email` `label_catalog_updated` event, but only the Gmail inbox sync sent it. The mailbox framework that syncs Outlook stored catalog changes silently:

- the settings worker's category sync, which reads Outlook's master category list every five minutes;
- the message read that stores a category the inbox hasn't seen yet. For a category made in Outlook and applied at once, this is the first place Macro sees it, and the later category sync then finds it already stored.

## Fix

- Both paths learn whether they changed the catalog: the category upserts return `xmax = 0` for a row they inserted, and the category sync counts the categories it deleted.
- When the catalog changed, they queue a `label_catalog_changed` event in the mailbox projection outbox, in the same transaction as the change.
- The projection sends `label_catalog_updated` to the inbox's viewers (the owner and delegates), as its other effects do. The web already reads the catalog again on that event.

## How it was found

A dev walk of label management on an Outlook inbox found it. A category changed in Outlook reached the database, but an open tab showed it only after a reload.

## Prevention

- Core projection tests pin that the event reaches every viewer and that an older sync generation's event reaches nobody.
- Database tests pin that the category sync announces an added or removed category and stays silent when nothing changed, and that a message read announces a new category once, imports included.
- An email e2e scenario checks the gateway push for a category made in Outlook and for one first seen on a message, and checks that a category sync with no change sends none. The e2e coverage ledger no longer marks the event as Gmail-only.

## Prior art

- [#888](https://github.com/macro-inc/macro-internal/pull/888): the `label_catalog_updated` event and the web readers that refresh on it. Its ledger entry said Outlook categories "reach the catalog another way, which pushes nothing"; that gap is this bug.
- [#496](https://github.com/macro-inc/macro-internal/pull/496): a new mailbox projection event kind (`AddressBookContacts`), which an older worker defers for a newer one during a rolling deploy.
- [#838](https://github.com/macro-inc/macro-internal/pull/838): an Outlook change made outside Macro that storage dropped. Outlook-side changes need their own path to the open app, separate from what Macro writes.
- [#11288](https://github.com/macro-inc/macro/pull/11288): Outlook category writes go through their own command path, not Gmail's. Provider-specific catalog logic has to be fixed per provider.
- [#7461](https://github.com/macro-inc/macro/pull/7461): an Outlook category's id is its display name, so a rename in Outlook is a delete plus an add, and one announcement covers both.

---
pr: 11378
title: "fix(email): clean up the CRM after mail is deleted at Outlook"
date: 2026-11-19
area: "email"
crates:
  - "crm"
  - "email"
  - "email_db_client"
  - "email_e2e"
paths:
  - ".sqlx/query-4c9537cedc7c49dd506437d0a06ed2238b320e7d996e918f95028696fcfe86f3.json"
  - ".sqlx/query-58b52224defff0b5cf9aeb8b0c033222f202aa01ba4d4750501b0502a0df89f0.json"
  - ".sqlx/query-6546a39ae3fd8c6b16136e7f9e5883ad951549815f4c67b7c5766bfc2e476e2a.json"
  - ".sqlx/query-670c994eb8792b11a06a6353a3eb330a506cdbeead12fd04390853430a4edd83.json"
  - ".sqlx/query-721ae00cc7f99ecc0fc381b9d86eb0a4659f283b864c0cd9291687bc36c07e52.json"
  - ".sqlx/query-769723d2dfba2d12bbc4fd22b39d7dd5f1e043be22615a4dde3b62ea49b386b3.json"
  - ".sqlx/query-8836199bec1d69563bff190098f2e2a3aa14d1d50a9fc9befcadd70c2341e192.json"
  - ".sqlx/query-d69d677777a2e946c5620b5c21c6cab73811011d96f4f479ff2940a6d79b380f.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/outbound/companies_repo/email_privacy/interactions.sql"
  - "crates/crm/src/outbound/companies_repo/other_address_mail.sql"
  - "crates/crm/src/outbound/companies_repo/test/contact_emails.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/interaction_parity.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/reference_interactions.sql"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/crm_cleanup.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/delete_message.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/crm_cleanup.rs"
  - "crates/email_db_client/src/contacts/get.rs"
  - "crates/email_db_client/src/contacts/get/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/functions.toml"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/crm.rs"
severity: user-facing
source: backfilled
---

# fix(email): clean up the CRM after mail is deleted at Outlook

[#11378](https://github.com/macro-inc/macro/pull/11378), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

When mail is deleted from a Gmail inbox, the nightly CRM cleanup takes
out the correspondents nothing else ties to that mailbox. On an Outlook
inbox it never did: a correspondent whose only mail was deleted at
Outlook stayed in the team's CRM with that mailbox as a source.

Two things were missing. Outlook keeps a message deleted at the provider
as a row marked `provider_missing` (a recoverable tombstone), where Gmail
deletes the row, and:

- the Outlook deletion path (`MailboxIngest::absent`) left the cleanup
  job no candidate, so the job never looked at those contacts;
- the checks that decide whether a mailbox still has mail with an
  address counted tombstones, so even with a candidate the job would
  have kept the source, and a later population could restore it.

The Outlook end-to-end scenario for this
(`outlook_a_correspondent_leaves_the_crm_with_their_mail`) was kept as a
known bug; it now runs and passes.

## Fix

```
Outlook delete ──> absent(): mark provider_missing
                     └─ same tx, last: crm_cleanup_candidates
                        (sender of received mail, recipients of sent
                         mail, never a draft's; first report only)
nightly job ──> candidate ──> link_has_any_message_with  (tombstones left out)
                                └─ crm depopulate_contact
                                     └─ other_address_mail.sql (tombstones left out)
population ──> interactions.sql matching mail (tombstones left out)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/crm.rs`

## Prior art

_not recorded_

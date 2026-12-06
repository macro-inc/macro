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
source: enriched
---

# fix(email): clean up the CRM after mail is deleted at Outlook

[#11378](https://github.com/macro-inc/macro/pull/11378), merged 2026-11-19.

## Symptom

A correspondent could remain in team CRM after all their Outlook mail was deleted.

## Root cause

`MailboxIngest::absent` marked mail `provider_missing` without creating cleanup candidates. The remaining-mail checks also counted the tombstoned rows.

## Fix

The Outlook deletion transaction queues CRM cleanup candidates when it first marks mail missing. The remaining-mail and population paths exclude provider-missing messages so they do not retain or recreate the source.

## How it was found

The Outlook correspondent-removal E2E scenario was tracked as a known failure.

## Prevention

`crates/email_e2e/tests/crm.rs` enables the Outlook scenario. `crates/email/src/outbound/mailbox_pg/test/crm_cleanup.rs` and the contact and privacy tests cover tombstone exclusion.

## Prior art

None found.

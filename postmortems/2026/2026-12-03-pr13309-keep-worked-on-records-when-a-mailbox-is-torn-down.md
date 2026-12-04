---
pr: 13309
title: "fix(crm): keep worked-on records when a mailbox is torn down"
date: 2026-12-03
area: "crm"
crates:
  - "crm"
  - "docs"
paths:
  - ".sqlx/query-01a83d8867136c3d3b8bbe0c18ff4613ec8f0b2741f3d394360f88b3912b5bc8.json"
  - ".sqlx/query-2364411ace2a1246f890f752d59e108732c4672d362b19a08c400088b86a2669.json"
  - ".sqlx/query-2f181fc70c86031a0749bfe3ecae52157e881d897a0f7d7ef0a6e7221f488aa3.json"
  - ".sqlx/query-64e7cde1f0afb22ee1d9c01a4a077e9a6c0df60e16147f12c94c169821e9ad90.json"
  - ".sqlx/query-6550d0f315064644597446a8b71d84763ce40e8be6efb7146144dfacc2f81635.json"
  - ".sqlx/query-6ff5862768e6227fed0049fd64199828a2a27a8b64542b91b82db0930fc079f4.json"
  - ".sqlx/query-7f2373a4cd098ec126e54459667ce059e1b80e92a83f241f5afa5322dadc3697.json"
  - ".sqlx/query-bc1a4ccafbe1c013ffa88edcd10f92c6c40911be9cfc172d142f2a635f1f807a.json"
  - ".sqlx/query-dd2b314b7d030bc3b1056c2fd7cd073f4c1df20bae299f6355139c4763441a0c.json"
  - "apps/docs/product/crm.mdx"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/companies_repo.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/email_policy/source_changes.rs"
  - "crates/crm/src/outbound/companies_repo/mailbox_removal.rs"
  - "crates/crm/src/outbound/companies_repo/mailbox_removal/qualify.sql"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/api.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/source_changes.rs"
  - "crates/crm/src/outbound/companies_repo/test/mailbox_removal.rs"
severity: user-facing
source: backfilled
---

# fix(crm): keep worked-on records when a mailbox is torn down

[#13309](https://github.com/macro-inc/macro/pull/13309), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Disconnecting a mailbox from Macro, or a member leaving the team, tears down what that mailbox added to Customers. The teardown dropped the mailbox's sources, then deleted every person in the team left without a source and every company left without people. Only `manually_created` (and, for companies, email sync off) protected a record. Notes, properties, Contacts-property and pipeline references, list membership, favorites, reminders and renames didn't count, so a teammate's work on a person or company the mailbox had found was deleted with the mailbox.

Removing what a mailbox added already has a rule for "only this mailbox added it and nobody worked on it": `mailbox_removal/qualify.sql`. Teardown now uses that rule instead of its own.

## Fix

```
depopulate_link_in_team(team, link), one transaction
  lock the team's companies FOR UPDATE       unchanged: company-before-contact order
  qualify.sql(team, link, archived = false)  the removal's rule; archived companies stay
  lock the qualified people FOR UPDATE       as the removal does, then qualify again,
    and qualify again                        until every person in the set is locked
  delete the qualified people                sources cascade; per-id events when rules name them
  delete the qualified companies             domains cascade; same
  delete the link's remaining sources        kept records lose only this mailbox
  reconcile rule references                  unchanged, when the plain path deleted rows
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

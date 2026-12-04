---
pr: 11580
title: "fix(crm): leave archived contacts out of the operator filing pass"
date: 2026-11-20
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-d000b0667ec8a02a3fd9b96a90e1ff8ba84ca6e36501433ee2235e86514cd832.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/contact_filing.rs"
  - "crates/crm/src/inbound/axum_router/file_unfiled_contacts.rs"
  - "crates/crm/src/outbound/companies_repo/contact_filing.rs"
  - "crates/crm/src/outbound/companies_repo/test/contact_filing.rs"
severity: user-facing
source: backfilled
---

# fix(crm): leave archived contacts out of the operator filing pass

[#11580](https://github.com/macro-inc/macro/pull/11580), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The operator filing pass (`POST /internal/crm/teams/{team_id}/file-unfiled-contacts`) filed archived manual contacts too, creating visible companies whose only contacts were archived, which email sync never does. It now leaves an archived contact without a company and counts it as `skipped.archived`, checking the listed row and again under the contact's row lock, so a contact archived mid-batch is also left and any company its transaction inserted rolls back. The listing query only gains the `hidden` column; its plan along `crm_contacts_unfiled_email_idx` is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

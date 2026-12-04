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
source: enriched
---

# fix(crm): leave archived contacts out of the operator filing pass

[#11580](https://github.com/macro-inc/macro/pull/11580), merged 2026-11-20.

## Symptom

The operator CRM filing pass could create visible companies whose only contacts were archived.

## Root cause

The filing candidate path tracked manually created contacts but did not check their archival state.

## Fix

The repository loads the archived flag and revalidates it before applying a filing. The domain skips archived contacts and the operator endpoint reports their count.

## How it was found

_not recorded_

## Prevention

`crm/src/outbound/companies_repo/test/contact_filing.rs` covers skipping an archived contact.

## Prior art

None found.

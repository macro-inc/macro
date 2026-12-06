---
pr: 11577
title: "fix(crm): scan a contact's mail history once per population"
date: 2026-11-20
area: "crm"
crates:
  - "crm"
paths:
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/crm/src/outbound/companies_repo/email_privacy.rs"
  - "crates/crm/src/outbound/companies_repo/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_privacy/thread_exclusions.rs"
  - "crates/crm/src/outbound/companies_repo/test/population_scans.rs"
severity: user-facing
source: enriched
---

# fix(crm): scan a contact's mail history once per population

[#11577](https://github.com/macro-inc/macro/pull/11577), merged 2026-11-20.

## Symptom

CRM contact population repeatedly hit a 15-second statement timeout in a large mailbox during backfill.

## Root cause

In `CrmServiceImpl::populate_contact`, `may_contribute_contact` ran the full history scan before the no-op check. A job that wrote then ran the scan again in its transaction.

## Fix

Make the precheck admission-only in the CRM email privacy code. Skip already-covered jobs before reading message history, and scan once inside the population transaction.

## How it was found

Timeouts were isolated to the admission path for one mailbox, and a large fixture measured the per-contact scan cost.

## Prevention

Add `companies_repo/test/population_scans.rs` and update thread exclusion repository tests.

## Prior art

- [#11481](https://github.com/macro-inc/macro/pull/11481): Earlier change to where the population history scan ran relative to locking.

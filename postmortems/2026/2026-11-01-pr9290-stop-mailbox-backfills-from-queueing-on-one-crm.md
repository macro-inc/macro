---
pr: 9290
title: "fix(crm): stop mailbox backfills from queueing on one CRM domain lock"
date: 2026-11-01
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-1443d3a29f699b4ef3cf30c9591aa26ce5dc85b6603605b4eaa8d532d0cfff82.json"
  - "crates/crm/src/outbound/companies_repo.rs"
severity: user-facing
source: enriched
---

# fix(crm): stop mailbox backfills from queueing on one CRM domain lock

[#9290](https://github.com/macro-inc/macro/pull/9290), merged 2026-11-01.

## Symptom

Mailbox backfills could stall behind a single CRM advisory lock and build up the shared email queue.

## Root cause

`populate_contact` took the per-team and domain lock before checking whether a participant interaction would change any row.

## Fix

`crm/src/outbound/companies_repo.rs` checks without a lock whether the interaction would change a company, contact, or source row. Only jobs with possible writes take the lock and run the upsert.

## How it was found

Production monitoring showed more than 100 sessions queued on one key and advisory-lock waits consuming 98% of primary database time.

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 11428
title: "fix(crm): bound email rule target and company label lookups"
date: 2026-11-19
area: "crm"
crates:
  - "crm"
paths:
  - ".sqlx/query-08281eeddfc29de028c6c00ca6c16ed7cf8cb93489a8100dd7231768a7ad8142.json"
  - ".sqlx/query-5d3339a6355cf14434039d00a1f239daeae0ff0a6f24abd0bcc02dba408f12c0.json"
  - ".sqlx/query-643968eb7c1fcaba15ca0656eca4de89519be356d0a8170c5ebf95fae902bca1.json"
  - ".sqlx/query-7edc21e3de3406bf83b6a55e64dfaa113d4bcb4f6bb664348053befa5b9d2089.json"
  - ".sqlx/query-c5d60ea6405ff07b04bcc057b8d5c296a3f6612375194cb9ccae00312c30e62f.json"
  - ".sqlx/query-eddd125c00351d2a09c1ff560903afd24cd4d0ff3ef08e77d0053a9159b59c17.json"
  - ".sqlx/query-f9d03e7899cba3aca10afac21f54aa4e9d91d6665c5b5365f62fed92b5767fd0.json"
  - ".sqlx/query-fb10023fa21f68560235e03f8fb95e6527441c7254a27c3c57d81477fef2ad2a.json"
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/outbound/companies_repo/email_policy/targets.rs"
  - "crates/crm/src/outbound/companies_repo/list_companies_for_soup.sql"
  - "crates/crm/src/outbound/companies_repo/test/email_policy.rs"
  - "crates/crm/src/outbound/companies_repo/test/email_policy/targets.rs"
  - "crates/crm/src/outbound/companies_repo/test/list_companies_for_soup.rs"
severity: user-facing
source: enriched
---

# fix(crm): bound email rule target and company label lookups

[#11428](https://github.com/macro-inc/macro/pull/11428), merged 2026-11-19.

## Symptom

Validating an email policy or reading a small explicit company batch could scan many unrelated CRM rows.

## Root cause

With stale statistics, the planner could start from broad team predicates instead of the provided IDs. Locking during the lookup also could precede the final team filter.

## Fix

Fence primary-key lookups before applying team and visibility filters. Resolve authorized targets before taking sorted locks, and scope history reads to the matched company IDs.

## How it was found

_not recorded_

## Prevention

Added lookup coverage in `companies_repo/test/email_policy/targets.rs` and `companies_repo/test/list_companies_for_soup.rs`.

## Prior art

None found.

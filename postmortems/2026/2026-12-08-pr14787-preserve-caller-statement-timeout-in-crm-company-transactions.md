---
pr: 14787
title: "fix(crm): preserve caller statement timeout in company transactions"
date: 2026-12-08
area: "crm"
crates:
  - "crm_outbound"
paths:
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/company_domains.rs"
severity: internal
source: written
---

# fix(crm): preserve caller statement timeout in company transactions

[#14787](https://github.com/macro-inc/macro/pull/14787).

## Symptom

The `crm_outbound` test `legacy_hide_and_link_teardown_preserve_the_callers_statement_timeout` failed on `main` with `mutation replaced the caller statement timeout` during `set_company_hidden`.

## Root cause

PR #14722 added unconditional `SET LOCAL statement_timeout = '15s'` statements to `set_email_sync`, `set_company_hidden`, `get_company_for_team`, and `update_company_domain_rows`. In `set_company_hidden`, this ran before the existing caller-preserving `set_config('statement_timeout', CASE WHEN current_setting('statement_timeout') = '0' THEN '15s' ELSE current_setting('statement_timeout') END, true)` in the un-hide branch, overwriting any caller-configured timeout.

## Fix

Added a shared `CompaniesRepositoryImpl::set_default_statement_timeout` helper using the existing caller-preserving `set_config` statement, replaced the four unconditional `SET LOCAL statement_timeout = '15s'` sites from #14722 with it, and removed the now-redundant `set_config` call in `set_company_hidden`'s un-hide branch.

## How it was found

Failing `crm_outbound` SQLx test `legacy_hide_and_link_teardown_preserve_the_callers_statement_timeout` on `main`.

## Prevention

The existing `legacy_hide_and_link_teardown_preserve_the_callers_statement_timeout` test covers `set_company_hidden` with a trigger that raises if any mutation replaces the caller's `statement_timeout`.

## Prior art

- [#13958](https://github.com/macro-inc/macro/pull/13958) introduced the caller-preserving `set_config('statement_timeout', ...)` pattern in `set_company_hidden`.
- [#14722](https://github.com/macro-inc/macro/pull/14722) used the same caller-preserving pattern for `mailbox_removal.rs` while adding unconditional `SET LOCAL statement_timeout = '15s'` to the four company repository transactions.

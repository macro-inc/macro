---
pr: 9606
title: "fix(soup): omit email threads when the CRM domain scope is rejected"
date: 2026-11-05
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/domain/service.rs"
  - "crates/soup/src/domain/service/tests.rs"
  - "crates/soup/src/domain/service/tests/crm_scope.rs"
severity: user-facing
source: enriched
---

# fix(soup): omit email threads when the CRM domain scope is rejected

[#9606](https://github.com/macro-inc/macro/pull/9606), merged 2026-11-05.

## Symptom

The Soup AST endpoint returned HTTP 500 for CRM email scopes rejected as missing or forbidden. Bursts of these responses tripped the load balancer monitor.

## Root cause

The email domain precheck returned `CrmDomainNotFound` or `CrmDomainNotPermitted`, and `handle_email_request` propagated either error out of the whole Soup request.

## Fix

Match those two errors in `crates/soup/src/domain/service.rs` and leave email threads out of the result while the other sources continue. Propagate other email failures normally.

## How it was found

The load balancer 5xx monitor and matching domain validation errors identified the issue.

## Prevention

No new regression test added.

## Prior art

- [#9572](https://github.com/macro-inc/macro/pull/9572): Kept archived company pages mounted after disabling team email sync, causing their open Emails section to refetch.

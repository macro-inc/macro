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
source: backfilled
---

# fix(soup): omit email threads when the CRM domain scope is rejected

[#9606](https://github.com/macro-inc/macro/pull/9606), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

`POST /items/soup/ast` returned 500 whenever a CRM-scoped query (`ecd`)
named a domain that email's CRM precheck rejects: "CRM domain … not found
for this team" or "… is not permitted for CRM-scoped queries". These
errors came in bursts that tripped the ALB 5xx monitor. Responses took
12–19 ms, so nothing was overloaded; the request was being turned away
by its own validation.

Root cause:

- The company page's Emails section sends the company's domains as `ecd`
  (the Team view, `features/crm/queries/company-emails.ts`).
  `EmailServiceImpl::validate_crm_scope` (`crates/email/src/domain/service/previews.rs`)
  rejects a domain with `CrmDomainNotPermitted` when its company is hidden
  or has email sync off, and with `CrmDomainNotFound` when the team has no
  `crm_domains` row for it.
- Soup forwards that as `SoupErr::EmailErr`, and `SoupHandlerErr::from`
  only special-cases CRM team/admin/record errors, so it falls through to
  `Internal` → 500 ("http request failed" in `macro_tower_layers`).
- One rejected leg fails the whole Soup request, because
  `handle_email_request` propagates with `?`.

Why it started now: #9572 (merged minutes before the first error) made
archive a confirmed action that also turns team email sync off, and it
keeps the archived company's page open with an archived status and a
Restore control. Before, hiding navigated away (see the comment on
`wipeCompanyEmailCache`). The page now stays mounted and its visibility
refresh refetches the Emails query, which fails the precheck for every
archived company. #9308 (merged the day before) adds a domain blocklist,
which hides a company whenever one of its domains is blocked, and the same
failure follows from it. The not-found case is the same query when the
client still holds a company's domains that the team's CRM no longer
has, for example after removal.

The Emails section already expects an empty list for these companies: it
shows "Email sync is disabled for this company." when it gets no threads.
A 4xx would show an error state in its place.

## Fix

```
POST /items/soup/ast {ecd: [domain], ...}
  └─ SoupImpl::handle_email_request
       └─ email.get_email_thread_previews ── validate_crm_scope
            ├─ Ok(page)                         → email threads
            ├─ CrmDomainNotFound / NotPermitted → no email threads, warn log   (was: 500)
            └─ any other error                  → propagates unchanged
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/soup/src/domain/service/tests.rs`
- `crates/soup/src/domain/service/tests/crm_scope.rs`

## Prior art

_not recorded_

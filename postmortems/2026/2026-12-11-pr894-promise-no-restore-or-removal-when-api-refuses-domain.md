---
pr: 894
title: "fix(crm): promise no restore or removal when the API refuses a domain"
date: 2026-12-11
area: "crm"
crates:
  - "crm_core"
  - "crm_inbound"
  - "backend_integration_tests"
paths:
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "crates/databases/crm/core/src/company_domains.rs"
  - "crates/databases/crm/core/src/model.rs"
  - "crates/databases/crm/inbound/src/axum_router.rs"
  - "crates/databases/crm/inbound/src/axum_router/company_domains.rs"
  - "crates/databases/crm/inbound/src/axum_router/company_domains/test.rs"
  - "crates/databases/crm/inbound/src/toolset.rs"
  - "crates/databases/crm/inbound/src/toolset/test.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/company_contacts.rs"
  - "postmortems/2026/2026-12-11-pr894-promise-no-restore-or-removal-when-api-refuses-domain.md"
severity: internal
source: written
---

# fix(crm): promise no restore or removal when the API refuses a domain

[#894](https://github.com/macro-inc/macro-internal/pull/894).

## Symptom

When a domain was held by a company the caller can't see, Ask Macro and the REST API said an archived company had it and a team admin could restore it. That is false when the holder is a teammate's private company, admins included. A refusal that named the holder, in the app and through the API, said to remove the domain there first, which the reader often can't do. Private records can't be authored in production yet, so only internal testing reached the private case.

## Root cause

#839 made a teammate's private company answer exactly as an archived one does, so the refusal reveals nothing. The texts for a withheld holder were written when an archived company was the only case, and only the app's message was changed (#878). The named message predates both: it assumed anyone could remove a domain from another company, but removing one needs an admin when that company's sync is off, a rename when the domain names the company, and a restore when the company is archived.

## Fix

The AI tool and REST texts for a withheld holder now say only that a company the caller can't see has the domain, as the app does. Named refusals state the fact, without telling the reader to remove the domain. The AI tool's create-company hint for an unlisted company points admins to `include_hidden` instead of saying it is archived, and the by-domain lookup hint no longer says archived either. The `CompanyDomainTaken` doc comment now names both cases.

## How it was found

Independent review of #878 found the same promise in the server texts and in the app's named message.

## Prevention

`a_domain_held_out_of_sight_promises_no_restore` (toolset) and `a_domain_conflict_promises_nothing_the_caller_cant_do` (REST) check that these refusals don't say archived, restore or admin, and that a named refusal doesn't say remove. Both fail with the old texts. The app's wording isn't asserted, per the web testing rules.

## Prior art

- [#878](https://github.com/macro-inc/macro-internal/pull/878) changed the app's message for a withheld holder and left the server texts.
- [#839](https://github.com/macro-inc/macro-internal/pull/839) made a private company's domain answer as an archived company's does, so the refusal does not disclose a private record.
- [#11937](https://github.com/macro-inc/macro/pull/11937) added domain editing and the archived-holder texts.

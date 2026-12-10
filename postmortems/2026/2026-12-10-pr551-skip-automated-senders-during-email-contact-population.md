---
pr: 551
title: "fix(crm): skip automated senders during email contact population"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "docs"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/docs/product/crm.mdx"
  - "crates/databases/crm/core/Cargo.toml"
  - "crates/databases/crm/core/src/generic_email_domains.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/email_policy_work.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_policy/history.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/populate_contact.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr551-skip-automated-senders-during-email-contact-population.md"
severity: user-facing
source: written
---

# fix(crm): skip automated senders during email contact population

[#551](https://github.com/macro-inc/macro-internal/pull/551).

## Symptom

Automated senders (such as `noreply@`, `no-reply@`, `donotreply@`, `notifications@`, `bounce@`, `mailer-daemon@`, `postmaster@`, and automated subdomains such as a `noreply` or `bounce` subdomain) still created CRM companies and contacts during live and historical email population.

## Root cause

Email sync producers deliberately pass unfiltered message participants to CRM so `crm_core` remains the single source of truth for CRM eligibility, while `generic_email_domains.rs` assumed an upstream local-part filter had already dropped automated addresses. Neither `CrmServiceImpl::populate_contact_with_hints` nor `EmailPolicyWorkService::populate_history_contact` checked `subsequence_match::ranking::is_automated_recipient`, only filtering provider domains via `is_generic_email_domain`.

## Fix

Called Mail's shared automated-address predicate `subsequence_match::ranking::is_automated_recipient` on the lowercased local part and domain in both `CrmServiceImpl::populate_contact_with_hints` and `EmailPolicyWorkService::populate_history_contact` before admission queries, domain directory enrichment, or company/contact writes. Existing records and depopulation cleanup paths remain untouched, and CRM module, customer, and agent docs were updated to match.

## How it was found

User report of no-reply and automated email senders creating unwanted CRM customer and company records, confirmed by inspecting email-to-CRM population paths and read-only dev CRM records.

## Prevention

Added unit coverage in `crates/databases/crm/core/src/service/test.rs` (`automated_senders_do_not_populate_crm`) and Postgres integration tests in `crates/databases/crm/outbound/src/companies_repo/test/populate_contact.rs` and `crates/databases/crm/outbound/src/companies_repo/test/email_policy/history.rs` verifying that automated local parts and automated subdomains create neither companies nor contacts across live, hint-recovery, and history population while ordinary and human role addresses continue to populate.

## Prior art

- [#363](https://github.com/macro-inc/macro-internal/pull/363) `postmortems/2026/2026-12-09-pr363-hide-noreply-subdomains-from-people-suggestions.md`: extended `subsequence_match::ranking::is_automated_recipient` to check subdomain labels (excluding the last two domain labels) alongside local parts.
- [#238](https://github.com/macro-inc/macro-internal/pull/238) `postmortems/2026/2026-12-09-pr238-hide-automated-addresses-in-guest-suggestions.md`: shared automated-address suppression across calendar and Quick Access recipient pickers.
- [#250](https://github.com/macro-inc/macro-internal/pull/250) `postmortems/2026/2026-12-08-pr250-rank-composer-recipients-by-frecency-and-local-part.md`: wired `is_automated_recipient` into `email_core` recipient scoring with shared browser/Rust fixtures.
- [#8799](https://github.com/macro-inc/macro/pull/8799) `postmortems/2026/2026-10-30-pr8799-commit-the-typed-recipient-and-hide-automated.md`: introduced composer automated-sender suppression by local part.

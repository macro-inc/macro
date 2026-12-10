---
pr: 567
title: "fix(crm): match bulk-sender parent domains on label boundaries"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "crates/databases/crm/core/src/generic_email_domains.rs"
  - "crates/databases/crm/core/src/generic_email_domains/test.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr567-match-bulk-sender-parent-domains-on-label-boundaries.md"
severity: user-facing
source: written
---

# fix(crm): match bulk-sender parent domains on label boundaries

[#567](https://github.com/macro-inc/macro-internal/pull/567).

## Symptom

Numbered, regional, and tenant-specific email-service-provider and marketing-automation subdomains bypassed `crm_core::generic_email_domains::is_generic_email_domain` and created unwanted CRM companies and contacts during email sync.

## Root cause

`is_generic_email_domain` checked `BULK_SENDER_DOMAINS` with exact string equality (`contains_ci`) and listed only point-in-time shard hosts observed in earlier samples. Any unlisted ESP shard or regional subdomain failed the exact-string lookup even when its parent domain was pure bulk-sending infrastructure, and lacked automated-recipient markers (`noreply`, `notifications`, `bounce`) caught by `subsequence_match::ranking::is_automated_recipient`.

## Fix

Switched `BULK_SENDER_DOMAINS` matching in `crm_core::generic_email_domains::is_generic_email_domain` to dot-separated label-boundary suffix matching (`matches_domain_or_subdomain`) while keeping consumer, disposable, alias-forwarder, SaaS-vendor, and consumer-brand lists exact-match, and replaced point-in-time shard hosts in `BULK_SENDER_DOMAINS` with their dedicated non-corporate ESP parent domains and bulk-sending parent subdomains. Corporate apex domains remain unblocked so real business correspondents continue to populate, and existing CRM records remain untouched.

## How it was found

Identified during the automated-sender CRM population investigation while auditing multi-label `crm_domains` entries on the development database.

## Prevention

Added unit tests in `crates/databases/crm/core/src/generic_email_domains/test.rs` and `crates/databases/crm/core/src/service/test.rs` covering exact and multi-level ESP subdomains, partial-label and malformed-dot boundary rejection, allowed corporate apex domains, canonical lowercase list invariants, and manual company creation rejection.

## Prior art

- [#551](https://github.com/macro-inc/macro-internal/pull/551) `postmortems/2026/2026-12-10-pr551-skip-automated-senders-during-email-contact-population.md`: wired `subsequence_match::ranking::is_automated_recipient` into live and history CRM email population for automated local parts and automated subdomain labels, leaving non-marker ESP shard domains to `is_generic_email_domain`.
- [#363](https://github.com/macro-inc/macro-internal/pull/363) `postmortems/2026/2026-12-09-pr363-hide-noreply-subdomains-from-people-suggestions.md`: extended `is_automated_recipient` to check subdomain labels for automated mailbox markers only.
- [#8836](https://github.com/macro-inc/macro/pull/8836) `postmortems/2026/2026-11-02-pr8836-allow-a-misclassified-business-domain.md`: established that `is_generic_email_domain` also gates manual company creation, so blocklist additions must preserve legitimate corporate correspondent domains.
- [#11167](https://github.com/macro-inc/macro/pull/11167) `postmortems/2026/2026-11-18-pr11167-refuse-blocking-a-domain-that-hides-your-own.md`: enforced dot-boundary label matching on CRM domain rules so partial-label suffixes never collide.
- [#1447](https://github.com/macro-inc/macro/pull/1447) `postmortems/2026/2026-02-10-pr1447-populate-null-contact-names.md`: introduced parent-domain and dot-boundary subdomain matching for ESP domains in `email_utils::generic_email`.

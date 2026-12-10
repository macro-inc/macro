---
pr: 556
title: "fix(crm): resolve company names from site names instead of page titles"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "docs"
  - "unfurl_core"
paths:
  - "Cargo.lock"
  - "apps/docs/product/crm.mdx"
  - "crates/databases/crm/core/src/company_metadata_resolver.rs"
  - "crates/databases/crm/outbound/Cargo.toml"
  - "crates/databases/crm/outbound/src/unfurl_resolver.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test.rs"
  - "crates/integrations/unfurl/core/src/ports.rs"
  - "crates/integrations/unfurl/core/src/service.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr556-resolve-company-names-from-site-names-instead-of-page-titles.md"
severity: user-facing
source: written
---

# fix(crm): resolve company names from site names instead of page titles

[#556](https://github.com/macro-inc/macro-internal/pull/556).

## Symptom

CRM companies created automatically from email domains sometimes received full website page titles or slogans (such as `"Welcome | Name..."` or `"Home - Name"`) as their display name instead of the company or brand name.

## Root cause

`UnfurlCompanyMetadataResolver::resolve` in `crates/databases/crm/outbound/src/unfurl_resolver.rs` copied `GetUnfurlResponse::title` directly into `DomainMetadata.name`. Because `GetUnfurlResponse::get_title` (`crates/integrations/unfurl/core/src/models.rs`) orders `property:og:title` ahead of `property:og:site_name` and `<title>` for link previews, homepage marketing headlines and composite `<title>` tags overshadowed site-name metadata and were persisted verbatim without separator or boilerplate stripping.

## Fix

Added `UnfurlService::meta_tags` on `unfurl_core::ports::UnfurlService` without altering `GetUnfurlResponse::get_title` for shared link previews, and updated `UnfurlCompanyMetadataResolver` to prefer explicit site-name meta tags (`og:site_name`, `application-name`, `apple-mobile-web-app-title`), decode HTML entities, strip page-title boilerplate, URLs, bare domains, and error/parked interstitials, and select the brand segment across separators using `psl` registrable-domain matching and tagline detection. Existing `crm_domain_directory` rows are left unchanged.

## How it was found

A user report noted that automatically created CRM company names included website title prefixes and separators; read-only inspection of dev `crm_domain_directory` entries confirmed that 20 of 25 unfurl-named companies carried page-title text.

## Prevention

Regression tests in `crates/databases/crm/outbound/src/unfurl_resolver/test.rs` verify site-name precedence over page titles/slogans, boilerplate and separator stripping across brand-left and brand-right titles, HTML entity decoding, public-suffix stem matching, and negative-cache resolution (`None`) for bare domains, slogan-only titles, and error/parked interstitials.

## Prior art

- [#8449](https://github.com/macro-inc/macro/pull/8449) `postmortems/2026/2026-10-21-pr8449-keep-unresolved-company-domains-pending-and.md`: `crm_domain_directory` caches resolved metadata permanently on first write (`WHERE enriched_at IS NULL`), so resolver fixes apply only to newly enriched or pending domains unless existing rows are explicitly migrated.

---
pr: 1349
title: "fix(crm): refuse for-sale pages and WordPress defaults, keep platform names on their own home page"
date: 2026-12-13
area: "crm"
crates:
  - "crm_outbound"
  - "unfurl_core"
  - "unfurl_outbound"
paths:
  - "crates/databases/crm/outbound/src/unfurl_resolver.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/for_sale_pages.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/not_company_names.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test/sale_pages_defaults_and_platform_homes.rs"
  - "crates/integrations/unfurl/core/src/ports.rs"
  - "crates/integrations/unfurl/outbound/src/reqwest_fetcher.rs"
  - "postmortems/2026/2026-12-13-pr1349-refuse-for-sale-pages-and-wordpress-defaults.md"
severity: user-facing
source: written
---

# fix(crm): refuse for-sale pages and WordPress defaults, keep platform names on their own home page

[#1349](https://github.com/macro-inc/macro-internal/pull/1349).

## Symptom

Companies whose domain is parked or for sale were named from the sale
notice ("Buy x.example", "Premium Domain", "Parked Domain name on …").
Sites left on WordPress's defaults were named "My WordPress Blog" or "Just
another WordPress site". A domain that redirects to a platform's own home page,
such as an acquired product's domain, lost the platform's name for its tagline
or no name.

## Root cause

The site-name refusals of #1338 refused a registrar's or platform's name as a
whole segment. A sale notice carried other segments that named neither ("Buy
x.example", "Premium Domain"), so refusing the registrar's segment left one of
those as the name. WordPress's defaults were not a refused kind. The platform
rule could only see the requested domain, because the fetcher dropped the URL
a redirect ended on. So a platform's alias domain looked like any custom
domain the platform hosts.

## Fix

- A whole-text check refuses pages that say their own domain is for sale or
  parked, unless the page also spells the domain's brand. "For sale" counts
  only when its subject is the domain (the word for domain in the languages
  sale pages use, or a bare domain name).
- WordPress's default names and taglines are a refused kind, recognized by
  their words in the languages WordPress ships.
- The fetcher records the final URL after redirects in the tag map. A hosting
  platform's name stays when that URL is the root of the platform's own
  domain, and stays refused on a profile, a site under a hosting suffix,
  another platform subdomain, a hosted custom domain, a registrar's page and
  a forward whose query names the lapsed domain.

## How it was found

The dry run of the stored-name re-resolve showed these shapes among the names
the earlier rules left or uncovered.

## Prevention

`unfurl_resolver/test/sale_pages_defaults_and_platform_homes.rs` covers each
kind with fictional names, and each case resolves differently before the
change. Guards hold the real names that resemble these kinds: listings for
sale, marketplace pages, platform profiles and hosted custom domains.
`reqwest_fetcher.rs` checks that the final URL is recorded.

## Prior art

- [#1338](https://github.com/macro-inc/macro-internal/pull/1338): the site-name
  refusals this extends. It refused registrar names as whole segments, which
  left the rest of a sale notice standing.
- [#556](https://github.com/macro-inc/macro-internal/pull/556): the resolver
  prefers a site's own name over its page title, and refusals fall back like a
  missing site name.
- [#8449](https://github.com/macro-inc/macro/pull/8449): the directory is
  first write wins, so these rules reach stored names only through the
  re-resolve CLI.

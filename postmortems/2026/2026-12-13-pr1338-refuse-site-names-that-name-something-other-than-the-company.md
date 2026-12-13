---
pr: 1338
title: "fix(crm): refuse site names that name something other than the company"
date: 2026-12-13
area: "crm"
crates:
  - "crm_outbound"
paths:
  - "crates/databases/crm/outbound/src/unfurl_resolver.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/not_company_names.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test.rs"
  - "postmortems/2026/2026-12-13-pr1338-refuse-site-names-that-name-something-other-than-the-company.md"
severity: user-facing
source: written
---

# fix(crm): refuse site names that name something other than the company

[#1338](https://github.com/macro-inc/macro-internal/pull/1338).

## Symptom

Some companies named from their website showed a name that was not the
company's: "Default", "null", "My Blog", a localized "Home", the hosting or
design platform the site runs on, a registrar's parked page, a hosting default
page ("Index of /", "Account Suspended"), image alt text or a page control
("Scroll to top"), "Follow us on <social network>", casino spam on a hijacked domain,
or the name said twice ("Acme Tours - Acme Tours").

## Root cause

#556 made the resolver prefer a site's own name (`og:site_name`,
`application-name`) over its page title, and accepted any site name that was
not a URL, an error interstitial or a short list of English page labels. Site
builders, parked domains, hosting defaults and themes fill those tags with
their own text, so that text became the company's name. A name repeated
around a weak separator was kept whole because four words were too few to
split a site name.

## Fix

A new `not_company_names` module holds the refusals, and `clean_segment`
drops a segment that is wholly a placeholder (CMS defaults, a localized
"Home"), a platform or registrar name (with or without its domain suffix), a
control panel's default page, page furniture (alt text and controls such as
arrows, icons, "Back to top", cookie banners) or a call to action ("Follow
us", "Find us on <social network>"). Each holds only when the domain does not
carry the same word, so a company called "Default" on its own domain keeps its
name; a platform's name is also refused on the platform's tenant subdomains.
Parked, expired, suspended, directory-listing and web-server default pages
join the whole-text interstitials, as do hosting placeholder pages (on a
domain that is not itself called Placeholder) and gambling spam that
advertises casinos outside the self-exclusion scheme. A phrase of two or more
words said twice, around a separator or not and optionally followed by a page
label, is said once and then checked like any other segment; a single doubled
word ("Bora Bora") stays. A refused candidate falls through to the next one,
as a missing site name does.

## How it was found

A dry run of the company name re-resolve against production showed a handful
of new names worse than the old ones, all from this resolver; email sync gives
new companies the same names.

## Prevention

`unfurl_resolver/test.rs` covers each kind with fictional names, each case
resolving differently on main, plus look-alike real names that must keep
their names (a "Default Ltd", a "Default" on its own domain, a doubled place
name, a casino company, a cookie bakery).

## Prior art

- [#556](https://github.com/macro-inc/macro-internal/pull/556): introduced
  this resolver; the refusals extend its own pipeline and test file rather
  than adding a second filter.
- [#619](https://github.com/macro-inc/macro-internal/pull/619): names are
  decoded before any rule runs, so the new rules match decoded text.
- [#8449](https://github.com/macro-inc/macro/pull/8449): the directory is
  first write wins, so stored names change only when they are re-resolved;
  the company name re-resolve run does that.

---
pr: 619
title: "fix(crm): decode HTML codes in existing company names"
date: 2026-12-10
area: "crm"
crates:
  - "crm_outbound"
  - "macro_db_client"
paths:
  - "crates/databases/crm/outbound/src/unfurl_resolver.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210105612_crm_decode_html_codes_in_company_names.sql"
  - "crates/macro_db/macro_db_client/tests/crm_decode_html_codes_in_company_names.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr619-decode-html-codes-in-existing-company-names.md"
severity: user-facing
source: written
---

# fix(crm): decode HTML codes in existing company names

[#619](https://github.com/macro-inc/macro-internal/pull/619).

## Symptom

Some automatic company names showed HTML character references, such as
"Websites &amp; automation" for "Websites & automation", in the company
picker, lists and record headers. Some company descriptions, shown on AI tool
company cards, did the same.

## Root cause

When a website has no site-name metadata, the CRM resolver names the company
from its `<title>`. The shared unfurl parsers read `<title>` with scraper's
`inner_html()`, which serializes the text again and turns `&` into `&amp;` and a
no-break space into `&nbsp;`. Until #556 the resolver stored that text as it
was. #556 decodes new names, but a resolved `crm_domain_directory` row is
first-write-wins: the resolver's upsert only fills pending rows, so names stored
before it never change. Descriptions come from `og:description`, which the
parser decodes once, but the resolver stored them as they came, so a site that
escaped its description twice left codes in it.

## Fix

The resolver now decodes descriptions the way it decodes names: one pass of
`html_escape::decode_html_entities`, whitespace collapsed and trimmed, and no
description when nothing is left. An additive migration decodes the stored names
and descriptions in one pass of its own: named references (HTML 4 plus
`&apos;`, a subset of the full HTML table `html_escape` knows, which covered
every named reference stored on production when it was written), decimal and hex
references, then whitespace collapsed and trimmed with the same whitespace set
as Rust's `split_whitespace`, whatever the database collation. Unknown names,
invalid code points and the Windows-1252 codes 128 to 159 stay as they are
(production had none of the last), and a value that decodes to nothing becomes
NULL, as the resolver stores a page that gives no name. A name the resolver
already decoded once, from a site that escaped it twice, is decoded again,
which is what a browser shows. Each column is rewritten only when it carries a
reference. It is one `UPDATE` of the matching rows under a 5 s lock timeout and
a 60 s statement timeout. At production size (607k rows; 6.6k names and 298
descriptions matching) it took about two seconds on Postgres 14.

## How it was found

A dev walk of the CRM pages, where the company picker showed a name with
`&amp;`.

## Prevention

`crates/macro_db/macro_db_client/tests/crm_decode_html_codes_in_company_names.rs`
runs the migration over a directory holding each case (named, numeric, hex,
doubly escaped, unknown, invalid, Unicode spaces, whitespace only, no codes,
NULL) for names and descriptions, and asserts each stored value and that a
column without codes is left as stored. New names are covered by #556's resolver tests, and new
descriptions by `unfurl_resolver/test.rs`.

## Prior art

- [#556](https://github.com/macro-inc/macro-internal/pull/556): decodes new
  names in `crates/databases/crm/outbound/src/unfurl_resolver.rs`; this migration
  mirrors that decode for rows it left alone.
- [#14705](https://github.com/macro-inc/macro/pull/14705)
  `crates/macro_db/macro_db_client/migrations/20261208072135_crm_contact_email_team_scope.sql`:
  a large CRM backfill pages in 1,000-row commits with a per-page lock timeout.
  This one touches about 1% of a 130 MB table in one bounded scan, so a single
  statement with a lock timeout is enough.
- [#12775](https://github.com/macro-inc/macro/pull/12775)
  `postmortems/2026/2026-12-01-pr12775-rerun-the-task-date-backfill-and-document-the.md`:
  a backfill that ran before its consumer was live missed data. Here the name
  fix (#556) is already on main, so names resolved after this release are
  decoded at write time. The description fix ships with this migration, which
  runs before the services deploy, so a description resolved by the old
  service during the rollout can keep its codes.

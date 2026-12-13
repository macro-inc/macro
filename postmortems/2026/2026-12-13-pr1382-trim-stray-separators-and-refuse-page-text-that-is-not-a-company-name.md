---
pr: 1382
title: "fix(crm): trim stray separators and refuse page text that is not a company name"
date: 2026-12-13
area: "crm"
crates:
  - "crm_outbound"
paths:
  - "crates/databases/crm/outbound/src/unfurl_resolver.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/not_company_names.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test.rs"
  - "crates/databases/crm/outbound/src/unfurl_resolver/test/separators_menus_and_page_text.rs"
  - "docs/runbooks/crm-company-name-reresolve.md"
  - "postmortems/2026/2026-12-13-pr1382-trim-stray-separators-and-refuse-page-text-that-is-not-a-company-name.md"
severity: user-facing
source: written
---

# fix(crm): trim stray separators and refuse page text that is not a company name

[#1382](https://github.com/macro-inc/macro-internal/pull/1382).

## Symptom

Some companies were named from page text that is not their name: a separator
left at one end ("Acme -", "| Acme"), a menu or navigation label ("Search",
"Menu"), a bot check or block page, a web host's placeholder or brand, an image
caption ("Acme Logo"), gambling spam on a hijacked domain, a maintenance notice
("Acme is under maintenance"), a sign-in page ("Webmail") or a social button.

## Root cause

The separator split only splits on a separator with text on both sides, so a
site name or title with nothing on one side kept the separator. The refusals
of #1338 and #1349 covered placeholders, platforms, registrars, sale pages,
WordPress defaults, page furniture beside a control word, calls to action and
one gambling phrase family. These kinds were not refused kinds, and nothing
cut the page text around a company's name.

## Fix

- Each part of a site name or title loses separators left at either end,
  before it is judged and again after the boilerplate strip. Guillemets that
  open and close a name stay.
- Menu and navigation labels, notices with no name, block pages, bot-check
  services and phrases (any word with "captcha"), web hosts and their
  placeholders, and test placeholders are refused kinds, unless the text
  matches the domain.
- Gambling spam refuses the whole text unless a part of it matches the
  domain: a spam brand, phrase, numbered or compound spam word, or an
  ordinary gambling word ("casino", "slot") right beside another, a spam word
  or country, or a recent year. An ordinary gambling word alone, or set apart
  by punctuation, stays, since real names carry it ("Resort & Casino", "Slot
  Cars").
- A notice that ends the text, or a host's note, is cut to the name before
  it. A sign-in page, a social network page or an image caption loses only
  the marked words, the filler next to them and a call to action at either
  end, and keeps the rest when it matches the domain; otherwise it falls back
  like a missing site name. A filler word the domain carries stays, and when
  the domain carries the marked word the whole text stays. Whether
  the weak separators split is judged before the cut, so a cut never changes
  that.

## How it was found

The production dry run of the stored-name re-resolve planned these shapes as
new names, so they were left out of its execute by hand.

## Prevention

`unfurl_resolver/test/separators_menus_and_page_text.rs` covers each kind with
fictional names, and every case resolves differently on main. Guards hold the
real names that resemble these kinds (ordinary gambling words, first names
and brands that are also spam words, words like "web", "mail" or "the"
around a sign-in word, abbreviation domains), and a domain that spells the
word keeps it. An independent review probed real-name shapes and its cases
are among the guards. Scoring the dry run's planned names locally with the
old and new rules
found every planned clear still refused, so plans built before the change
still merge, and only intended changes among the kept renames.

## Prior art

- [#1338](https://github.com/macro-inc/macro-internal/pull/1338): the site-name
  refusals this extends; a refused kind falls back like a missing site name
  unless the text matches the domain.
- [#1349](https://github.com/macro-inc/macro-internal/pull/1349): refused sale
  pages and defaults as whole texts, the model for the whole-text gambling
  check.
- [#556](https://github.com/macro-inc/macro-internal/pull/556): site names over
  page titles, and the separator split these trims follow.
- [#619](https://github.com/macro-inc/macro-internal/pull/619): decoded HTML
  codes before the name is judged, the same place the trims run.
- [#1335](https://github.com/macro-inc/macro-internal/pull/1335): the
  re-resolve whose `refuses_company_name` now follows these rules.

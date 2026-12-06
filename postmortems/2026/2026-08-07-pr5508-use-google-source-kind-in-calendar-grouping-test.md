---
pr: 5508
title: "fix(soup): use google source kind in calendar grouping test"
date: 2026-08-07
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
severity: user-facing
source: enriched
---

# fix(soup): use google source kind in calendar grouping test

[#5508](https://github.com/macro-inc/macro/pull/5508), merged 2026-08-07.

## Symptom

The Soup grouped-property calendar test failed on main.

## Root cause

The fixture in `grouping/test.rs` inserted a source kind that the calendar schema no longer accepted after #5483.

## Fix

The fixture uses the allowed Google source kind. The test still checks that a tagged calendar event participates in grouped property Soup.

## How it was found

The main test run reported `tagged_calendar_event_participates_in_grouped_property_soup` failing.

## Prevention

`crates/soup/src/outbound/pg_soup_repo/grouping/test.rs` updates the calendar fixture used by the existing regression test.

## Prior art

- [#5506](https://github.com/macro-inc/macro/pull/5506): fixed the other Soup test with the obsolete calendar source.
- [#5483](https://github.com/macro-inc/macro/pull/5483): restricted the accepted calendar source kind.

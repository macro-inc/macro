---
pr: 1189
title: "fix(item-filters): accept date ranges written as one map in ListEntities filters"
date: 2026-12-12
area: "item-filters"
crates:
  - "item_filters"
  - "soup_inbound"
paths:
  - "crates/search/item_filters/src/ast/date.rs"
  - "crates/search/soup/soup/inbound/src/toolset/list_entities.rs"
severity: user-facing
source: written
---

# fix(item-filters): accept date ranges written as one map in ListEntities filters

[#1189](https://github.com/macro-inc/macro-internal/pull/1189).

## Symptom

About 10.4k ListEntities tool calls a week failed with "invalid value: map,
expected map with a single key", so agents (mostly the memory agent's daily
research) got no items for a date window.

## Root cause

`DateLiteral` is an externally tagged serde enum, so a literal holds exactly
one comparator. Models write a window as one map,
`{"l":{"ua":{"gte":"<start>","lt":"<end>"}}}`, and the `ef` description even
advertised that form; the parser refused it.

## Fix

`deserialize_date_range_tree` rewrites each literal whose field holds two or
more of gt/gte/lt/lte into an AND of single-comparator literals before
parsing. ListEntities uses it for df, pf and ef, and the df and pf
descriptions show the range form.

## How it was found

Production error logs for the ListEntities tool, grouped by message.

## Prevention

Unit tests in `item_filters` and `soup_inbound` parse the range form and keep
the single-key form working.

## Prior art

- [#755](https://github.com/macro-inc/macro-internal/pull/755): tool-call
  parsing also had to accept the shape callers actually send.

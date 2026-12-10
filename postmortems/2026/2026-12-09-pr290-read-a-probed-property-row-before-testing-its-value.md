---
pr: 290
title: "fix(soup): read a probed property row before testing its value"
date: 2026-12-09
area: "soup"
crates:
  - "soup"
paths:
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/expanded/dynamic.rs"
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/expanded/dynamic/property_filter.rs"
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/expanded/dynamic/property_filter/test.rs"
  - "postmortems/2026/2026-12-09-pr290-read-a-probed-property-row-before-testing-its-value.md"
severity: user-facing
source: written
---

# fix(soup): read a probed property row before testing its value

[macro-inc/macro-internal#290](https://github.com/macro-inc/macro-internal/pull/290).

## Symptom

Measured locally after macro-inc/macro#14849: with `entity_properties` overestimated
(reltuples 10M), a 3,000-task project list filtered to one status took 11.2 s
(~110k buffers) instead of ~0.1 s, though every option probe was fenced.

## Root cause

The per-candidate probe put its `OFFSET 0` fence after the value test, so the
test was still inside the probe's own scan. Overestimating the table, Postgres
planned each probe as a `BitmapAnd` of the candidate's key and the status GIN
index, reading every task holding the option once per candidate.

## Fix

`per_candidate_property_exists` reads the candidate's row by its key behind a
fence and tests the value outside it, so only the key can pick an index. The
`?|` group and fenced entity-ref and date probes use the same shape. Locally
the project list at reltuples 10M went from 11.2 s to 0.12 s; fresh and
underestimated plans are unchanged.

## How it was found

Measuring the next change (task lists driven from their assignee or project
rows) under over- and underestimated statistics.

## Prevention

The SQL-shape tests expect every option probe to read its row behind the fence
before testing the value.

## Prior art

- macro-inc/macro#14849 (`2026-12-08-pr14849-probe-a-lone-select-option-per-candidate.md`): fenced the lone option; the fence sat after the value test.
- macro-inc/macro#10915 (`2026-11-16-pr10915-probe-each-candidate-for-or-ed-select-options.md`): the same fence for OR'ed options, with the same gap.

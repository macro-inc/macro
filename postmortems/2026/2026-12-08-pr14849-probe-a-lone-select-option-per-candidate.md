---
pr: 14849
title: "fix(soup): probe a lone select option per candidate"
date: 2026-12-08
area: "soup"
crates:
  - "soup"
paths:
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/expanded/dynamic.rs"
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/expanded/dynamic/property_filter/test.rs"
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/expanded/dynamic/test/option_filter.rs"
  - "postmortems/2026/2026-12-08-pr14849-probe-a-lone-select-option-per-candidate.md"
severity: user-facing
source: written
---

# fix(soup): probe a lone select option per candidate

[#14849](https://github.com/macro-inc/macro/pull/14849).

## Symptom

One Soup query shape (tasks created since a date, one status, newest first)
went from ~0.1 s to 5–20 s per call for about 21 hours, reading 250k–790k
buffers instead of ~60k, with the same rows returned. It comes from API callers
using `macro.workspace.query` with `sortBy: 'recently_created'`, at a flat ~92
calls an hour: scheduled code routines and scripts on user API keys, not the
Tasks view. The slow calls in that window came mostly from one code routine run
every 15 minutes and on each incoming email, and one external script on a
10-minute schedule.

## Root cause

`property_literal_predicate` left a single `SelectOption` test planned, so
Postgres could read it as a semi-join over every `entity_properties` row with
that option, across all viewers. The GIN `?` estimate is ~100x low; after
`entity_access` was re-analyzed the planner drove the page from all open tasks
in the database. #10915 fenced only OR'ed options.

## Fix

Probe every `SelectOption` literal per candidate (`OFFSET 0`) on every arm, so
its cost is bounded by the arm's candidates, not by the option's rows. Locally,
the stale-statistics plan dropped from 560k to 143k buffers.

## How it was found

Investigating slow task sorts: database query metrics showed one query
signature's buffers per call jump at a statistics refresh, with no deploy of
Soup code; request traces tied the slow calls to the API callers above.

## Prevention

`statuses_probe_each_task_of_a_broad_list` now asserts the single-status plan
probes `entity_properties` only inside a subplan; the SQL-shape tests expect the
fence on lone options.

## Prior art

- #10915 (`2026-11-16-pr10915-probe-each-candidate-for-or-ed-select-options.md`): fenced OR'ed options for the same misestimate; the lone option stayed planned.
- #6352 (`2026-09-11-pr6352-group-by-query-performance.md`): the grouped query enumerated accessible items before selective filters; apply filters on a bounded set.
- #11159, #10855, #10835: counted grants, access after named-id filters, and fixed-statement CRM task pages, which bound the candidate set the fence relies on.

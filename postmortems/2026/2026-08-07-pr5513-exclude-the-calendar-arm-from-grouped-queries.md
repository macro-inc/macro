---
pr: 5513
title: "fix(soup): exclude the calendar arm from grouped queries when its filter is impossible"
date: 2026-08-07
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
severity: user-facing
source: enriched
---

# fix(soup): exclude the calendar arm from grouped queries when its filter is impossible

[#5513](https://github.com/macro-inc/macro/pull/5513), merged 2026-08-07.

## Symptom

Grouped Soup views such as Tasks and Customers returned HTTP 500 from `POST /items/soup/ast/grouped`.

## Root cause

The grouped SQL builder kept the calendar arm even for the no-results NIL calendar filter. Its generated bind collided with an existing positional bind at `$1`, which PostgreSQL rejected as a type mismatch.

## Fix

In `soup/src/outbound/pg_soup_repo/expanded/dynamic.rs`, the calendar impossibility check omits the calendar arm from the grouped union for this filter. The query then avoids that conflicting bind.

## How it was found

The PR records PostgreSQL's `operator does not exist: text = uuid` error.

## Prevention

`soup/src/outbound/pg_soup_repo/grouping/test.rs` adds `grouped_soup_runs_when_calendar_arm_excluded`.

## Prior art

- [#5505](https://github.com/macro-inc/macro/pull/5505): Added the NIL calendar filter used by these queries.

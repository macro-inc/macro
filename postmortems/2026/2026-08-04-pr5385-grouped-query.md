---
pr: 5385
title: "fix(soup): grouped query"
date: 2026-08-04
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup): grouped query

[#5385](https://github.com/macro-inc/macro/pull/5385), merged 2026-08-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

the /items/soup/ast/grouped 500 was a UNION type-mismatch bug (introduced when calendar events were added in commit `56292616a`): untyped NULLs in the document/project arms resolve to text when a filter excludes the chat arm that normally anchors the boolean type, colliding with the calendar arm's NULL::boolean.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

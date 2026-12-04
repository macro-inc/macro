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
source: enriched
---

# fix(soup): grouped query

[#5385](https://github.com/macro-inc/macro/pull/5385), merged 2026-08-04.

## Symptom

A grouped list request to `/items/soup/ast/grouped` could return HTTP 500 when its filter excluded chats.

## Root cause

In `expanded/dynamic.rs`, untyped NULLs in the document and project UNION arms could resolve to text without the chat arm. That type conflicted with the calendar arm's boolean NULL.

## Fix

The grouped detail clauses explicitly cast placeholder NULLs to the types of their output columns. The UNION columns stay compatible even when a filter removes a branch.

## How it was found

The grouped endpoint returned a PostgreSQL UNION type mismatch.

## Prevention

`crates/soup/src/outbound/pg_soup_repo/grouping/test.rs` adds `grouped_soup_runs_when_chat_arm_excluded` with the mixed-item fixture.

## Prior art

None found.

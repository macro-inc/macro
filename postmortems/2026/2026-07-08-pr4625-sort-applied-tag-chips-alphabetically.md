---
pr: 4625
title: "fix(tags): sort applied tag chips alphabetically"
date: 2026-07-08
area: "tags"
crates: []
paths:
  - "js/app/packages/property/src/tags/useDocTags.ts"
severity: user-facing
source: enriched
---

# fix(tags): sort applied tag chips alphabetically

[#4625](https://github.com/macro-inc/macro/pull/4625), merged 2026-07-08.

## Symptom

Applied tag chips appeared in application order, so their order varied across rows.

## Root cause

`createDocTags` returned the resolved tags as collected.

## Fix

Sort by label in `useDocTags.ts`, breaking ties by scope and option ID. All consumers of the shared result receive the same order.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

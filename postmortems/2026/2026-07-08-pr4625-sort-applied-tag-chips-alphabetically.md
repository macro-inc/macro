---
pr: 4625
title: "fix(tags): sort applied tag chips alphabetically"
date: 2026-07-08
area: "tags"
crates: []
paths:
  - "js/app/packages/property/src/tags/useDocTags.ts"
severity: user-facing
source: backfilled
---

# fix(tags): sort applied tag chips alphabetically

[#4625](https://github.com/macro-inc/macro/pull/4625), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Applied tag chips rendered in application order, so labels looked shuffled and differed between rows. Sorts `appliedTags` alphabetically by label (scope then option id as tie-breakers) in the shared `createDocTags` core, so row chips, the overflow hover list, and the side-panel tags row all share one stable order across every taggable entity type.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

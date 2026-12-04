---
pr: 11668
title: "fix(search): let production search processing scale back down to three tasks"
date: 2026-11-20
area: "search"
crates: []
paths:
  - "infra/stacks/search-processing-service/service.ts"
severity: internal
source: enriched
---

# fix(search): let production search processing scale back down to three tasks

[#11668](https://github.com/macro-inc/macro/pull/11668), merged 2026-11-20.

## Symptom

Search processing still kept six production tasks as its minimum after the email backlog cleared.

## Root cause

`MIN_TASKS` in `infra/stacks/search-processing-service/service.ts` retained the temporary backlog-drain value.

## Fix

Return the production minimum and deploy desired count to three. Retain the CPU and backlog autoscaling rules.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

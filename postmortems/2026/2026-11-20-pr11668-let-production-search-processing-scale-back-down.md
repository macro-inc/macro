---
pr: 11668
title: "fix(search): let production search processing scale back down to three tasks"
date: 2026-11-20
area: "search"
crates: []
paths:
  - "infra/stacks/search-processing-service/service.ts"
severity: internal
source: backfilled
---

# fix(search): let production search processing scale back down to three tasks

[#11668](https://github.com/macro-inc/macro/pull/11668), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The production floor for search processing went from three to six tasks while the email backlog drained. The backlog has been clear since 20 Nov, so this restores the minimum and the deploy's desired count to three; autoscaling still adds tasks on CPU and on backlog age, up to ten.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 11340
title: "fix(search): keep six search processing tasks in production while the email backlog drains"
date: 2026-11-18
area: "search"
crates: []
paths:
  - "infra/stacks/search-processing-service/service.ts"
severity: internal
source: enriched
---

# fix(search): keep six search processing tasks in production while the email backlog drains

[#11340](https://github.com/macro-inc/macro/pull/11340), merged 2026-11-18.

## Symptom

The production search-processing backlog could persist without triggering autoscaling, even with a task near full CPU.

## Root cause

Three tasks consumed six email partitions, while the autoscaling metric averaged utilization across tasks.

## Fix

In `infra/stacks/search-processing-service/service.ts`, the production minimum increases to six. This gives the six partitions capacity to run without pairing two on each task.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#11178](https://github.com/macro-inc/macro/pull/11178): Set the previous production minimum of three tasks.

---
pr: 9913
title: "fix(local): bound FusionAuth's health check curl"
date: 2026-11-05
area: "local"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/docker-compose.yml"
severity: internal
source: enriched
---

# fix(local): bound FusionAuth's health check curl

[#9913](https://github.com/macro-inc/macro/pull/9913), merged 2026-11-05.

## Symptom

A local FusionAuth stack could accumulate zombie processes from timed-out health checks.

## Root cause

The shell probe piped an unbounded curl to grep. Docker could time out the shell while children from the pipeline remained.

## Fix

Set curl's maximum runtime to four seconds in `infra/stacks/fusionauth-instance/docker-compose.yml`. This lets curl exit before the probe's five-second deadline.

## How it was found

A local stack left running for six days accumulated thousands of zombie processes.

## Prevention

No new regression test added.

## Prior art

None found.

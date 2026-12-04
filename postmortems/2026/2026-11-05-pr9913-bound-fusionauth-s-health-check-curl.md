---
pr: 9913
title: "fix(local): bound FusionAuth's health check curl"
date: 2026-11-05
area: "local"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/docker-compose.yml"
severity: internal
source: backfilled
---

# fix(local): bound FusionAuth's health check curl

[#9913](https://github.com/macro-inc/macro/pull/9913), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

On timeout Docker kills the shell, not the pipeline, so a hung `curl | grep` outlives the probe. That's how a local stack left running from Oct 30 built up 18,248 zombies in 6 days. `init: true` is already on this service in main and handles the reaping; running stacks created before it don't have it until they're recreated. This line stops the orphans being made.

## Fix

Adds `--max-time 4` to FusionAuth's health check curl, inside the 5s health check timeout.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

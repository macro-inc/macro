---
pr: 1226
title: "fix persist local volumes"
date: 2026-01-28
area: "unknown"
crates: []
paths:
  - ".env-local.enc"
  - "docker-compose-databases.yml"
  - "docker-compose.yml"
  - "infra/stacks/fusionauth-instance/docker-compose.yml"
  - "infra/stacks/fusionauth-instance/justfile"
  - "infra/stacks/opensearch/docker-compose-opensearch.yml"
severity: user-facing
source: backfilled
---

# fix persist local volumes

[#1226](https://github.com/macro-inc/macro/pull/1226), merged 2026-01-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We need to have consistent volume names for docker-compose so we can persist setup jobs

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
